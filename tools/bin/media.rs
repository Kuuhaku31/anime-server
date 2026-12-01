
// tools/bin/media.rs
// 从逻辑路径表补齐媒体文件哈希和媒体内容元数据.

use std::{collections::HashSet, sync::Mutex, thread};
use anyhow::{Context, Result, bail};
use indicatif::{MultiProgress, ProgressBar, ProgressStyle};
use postgres::Row;

use anime_tool::kg::{logical_path::{LogicalPath, MediaFolders}, utils::{self, Md5Data, Sha256Data}};

/// 单次数据库请求的最大记录数.
const DB_BATCH_SIZE: usize = 1000;
/// 同时计算哈希的最大线程数, 限制磁盘并发和缓冲区占用.
const MAX_HASH_THREADS: usize = 8;

/// 描述从 Path 表读取的一条待处理媒体记录.
struct MediaCandidate {
    /// 文件在数据库中的逻辑地址.
    logical: LogicalPath,
    /// Path 表记录的文件大小.
    path_size: i64,
    /// Path File 表中已有的 SHA-256.
    file_sha256: Option<Sha256Data>,
    /// Media File 表中已有的前 16 MiB MD5.
    pre16mib_md5: Option<Md5Data>,
    /// Media File 表中已有的内容大小.
    media_size: Option<i64>,
}

/// 描述完成内容验证的媒体记录.
struct IndexedMedia {
    /// 文件在数据库中的逻辑地址.
    logical: LogicalPath,
    /// 文件 SHA-256.
    file_sha256: Sha256Data,
    /// 文件前 16 MiB 的 MD5.
    pre16mib_md5: Md5Data,
    /// 文件字节数.
    file_size: i64,
}

/// 读取命令参数并在同步失败时返回非零退出码.
fn main() {
    if let Err(error) = run() {
        eprintln!("媒体索引失败: {error:#}");
        std::process::exit(1);
    }
}

/// 只处理指定文件夹的媒体记录并保留单文件失败隔离.
fn run() -> Result<()> {
    let env = utils::EnvConfig::load(false)?;
    let folders = MediaFolders::parse(&env.folder_ids_json()?)?;
    let folder_ids = selected_folder_ids(&folders)?;
    let mut db = env.connect_configured()?;
    let rows = db.query(
        utils::sql!("media/select_index_candidates.sql"),
        &[&folder_ids],
    ).context("查询媒体索引候选失败")?;
    if rows.is_empty() {
        println!("指定文件夹中没有需要索引的媒体文件");
        return Ok(());
    }

    let candidates = rows.iter().map(read_candidate).collect::<Result<Vec<_>>>()?;
    let display = MultiProgress::new();
    let progress = display.add(utils::progress_bar(
        candidates.len(),
        utils::SYNC_PROGRESS_TEMPLATE,
        Some("检查媒体文件"),
    )?);
    let thread_count = thread::available_parallelism()
        .context("读取系统可用线程数失败")?.get().min(MAX_HASH_THREADS).min(candidates.len());
    let queue = Mutex::new(candidates.into_iter().enumerate());
    let results = Mutex::new(Vec::new());
    let style = ProgressStyle::with_template(
        "{spinner:.green} [{elapsed_precise}] {msg} [{bar:30.cyan/blue}] {bytes}/{total_bytes} {bytes_per_sec} ETA {eta}",
    )?;
    let bars = (0..thread_count).map(|_| {
        let bar = display.add(ProgressBar::new(0));
        bar.set_style(style.clone());
        bar
    }).collect::<Vec<_>>();
    println!("媒体哈希并行线程数: {thread_count}");
    thread::scope(|scope| -> Result<()> {
        let mut handles = Vec::with_capacity(thread_count);
        for bytes in bars {
            let queue = &queue;
            let results = &results;
            let folders = &folders;
            let progress = &progress;
            let display = &display;
            handles.push(thread::Builder::new().spawn_scoped(scope, move || -> Result<()> {
                let mut buffer = vec![0u8; utils::FILE_BUFFER_SIZE];
                loop {
                    let next = queue.lock()
                        .map_err(|_| anyhow::anyhow!("媒体任务队列锁异常"))?.next();
                    let Some((index, candidate)) = next else { break; };
                    let display_path = format!(
                        "{}/{}",
                        candidate.logical.folder_id,
                        candidate.logical.related_path
                    );
                    bytes.reset();
                    bytes.set_length(0);
                    bytes.set_message(format!("检查文件 {display_path}"));
                    let result = index_candidate(candidate, folders, &mut buffer, &bytes);
                    if let Err(error) = &result {
                        display.suspend(|| {
                            eprintln!("跳过媒体文件 {display_path}: {error:#}");
                        });
                    }
                    results.lock().map_err(|_| anyhow::anyhow!("媒体结果列表锁异常"))?
                        .push((index, result));
                    progress.inc(1);
                }
                bytes.finish_and_clear();
                Ok(())
            }).context("启动媒体哈希线程失败")?);
        }
        let mut error = None;
        for handle in handles {
            let result = handle.join().map_err(|_| anyhow::anyhow!("媒体哈希线程异常退出"))
                .and_then(|result| result);
            if error.is_none() {
                error = result.err();
            }
        }
        if let Some(error) = error { return Err(error); }
        Ok(())
    })?;
    let mut results = results.into_inner().map_err(|_| anyhow::anyhow!("媒体结果列表锁异常"))?;
    results.sort_unstable_by_key(|(index, _)| *index);
    let mut indexed = Vec::new();
    let mut failed = 0usize;
    for (_, result) in results {
        match result {
            Ok(record) => indexed.push(record),
            Err(_) => failed += 1,
        }
    }
    progress.finish_with_message("媒体文件检查完成");

    write_indexed(&mut db, &indexed)?;
    println!(
        "媒体索引完成: 成功 {}, 失败 {}",
        indexed.len(), failed
    );
    if failed > 0 {
        bail!("{failed} 个媒体文件处理失败, 其余成功记录已提交");
    }
    Ok(())
}

/// 解析并校验待处理 folder_id 参数.
fn selected_folder_ids(folders: &MediaFolders) -> Result<Vec<String>> {
    let ids = std::env::args().skip(1).collect::<Vec<_>>();
    if ids.is_empty() {
        bail!("用法: media <folder_id...>");
    }
    let mut unique = HashSet::new();
    for id in &ids {
        if !unique.insert(id) {
            bail!("folder_id 重复: {id}");
        }
        if folders.get(id).is_none() {
            bail!("FOLDER_IDS 未配置 folder_id: {id}");
        }
    }
    Ok(ids)
}

/// 将数据库行转换为具有可空哈希字段的候选记录.
fn read_candidate(row: &Row) -> Result<MediaCandidate> {
    let folder_id: String = row.try_get(0).context("读取 folder_id 失败")?;
    let related_path: String = row.try_get(1).context("读取 related_path 失败")?;
    let path_size: i64 = row.try_get(2).context("读取 Path 文件大小失败")?;
    let file_sha256 = optional_hash(row.try_get(3).context("读取路径 SHA-256 失败")?)?;
    let pre16mib_md5 = optional_md5(row.try_get(4).context("读取媒体 MD5 失败")?)?;
    let media_size = row.try_get(5).context("读取 Media File 文件大小失败")?;
    if path_size < 0 {
        bail!("Path 文件大小不能为负: {folder_id}/{related_path}");
    }
    Ok(MediaCandidate {
        logical: LogicalPath { folder_id, related_path },
        path_size,
        file_sha256,
        pre16mib_md5,
        media_size,
    })
}

/// 处理单个媒体文件并在索引数据不一致时显式返回错误.
fn index_candidate(
    candidate: MediaCandidate,
    folders: &MediaFolders,
    buffer: &mut [u8],
    progress: &ProgressBar,
) -> Result<IndexedMedia> {
    let path = folders.to_absolute(&candidate.logical)?;
    if candidate.media_size.is_some_and(|size| size != candidate.path_size) {
        bail!("Path 与 Media File 文件大小不一致: {}", path.display());
    }
    if candidate.pre16mib_md5.is_some() && candidate.media_size.is_none() {
        bail!("Media File 有 MD5 但缺少文件大小: {}", path.display());
    }
    let (file_sha256, pre16mib_md5, file_size) = match (
        candidate.file_sha256,
        candidate.pre16mib_md5,
        candidate.media_size,
    ) {
        (Some(hash), Some(md5), Some(size)) => {
            if size != candidate.path_size {
                bail!("Path 与 Media File 文件大小不一致: {}", path.display());
            }
            (hash, md5, size)
        }
        (None, _, _) => {
            let (hash, md5, size, _) = utils::hash_file(&path, buffer, progress)
                .with_context(|| format!("计算文件 SHA-256 失败: {}", path.display()))?;
            if size != candidate.path_size {
                bail!("文件读取大小与 Path 表不一致: {}", path.display());
            }
            (hash, md5, size)
        }
        (Some(hash), md5, _) => {
            let (calculated_md5, size) = match md5 {
                Some(md5) => (md5, candidate.path_size),
                None => utils::hash_file_prefix_md5(&path, buffer)
                    .with_context(|| format!("计算文件前缀 MD5 失败: {}", path.display()))?,
            };
            if size != candidate.path_size {
                bail!("文件读取大小与 Path 表不一致: {}", path.display());
            }
            (hash, calculated_md5, size)
        }
    };
    Ok(IndexedMedia {
        logical: candidate.logical,
        file_sha256,
        pre16mib_md5,
        file_size,
    })
}

/// 批量写入成功记录的路径哈希和媒体内容元数据.
fn write_indexed(db: &mut postgres::Client, indexed: &[IndexedMedia]) -> Result<()> {
    if indexed.is_empty() {
        return Ok(());
    }
    let mut tx = db.transaction().context("开始媒体索引事务失败")?;
    let path_stmt = tx.prepare(utils::sql!("media/upsert_path_hashes.sql"))
        .context("准备更新路径 SHA-256 失败")?;
    let media_stmt = tx.prepare(utils::sql!("media/upsert_media_files.sql"))
        .context("准备更新媒体内容元数据失败")?;
    for chunk in indexed.chunks(DB_BATCH_SIZE) {
        let folder_ids = chunk.iter().map(|file| file.logical.folder_id.clone())
            .collect::<Vec<_>>();
        let paths = chunk.iter().map(|file| file.logical.related_path.clone())
            .collect::<Vec<_>>();
        let hashes = chunk.iter().map(|file| file.file_sha256.as_slice())
            .collect::<Vec<_>>();
        tx.execute(&path_stmt, &[&folder_ids, &paths, &hashes])
            .context("写入路径 SHA-256 失败")?;
        let md5s = chunk.iter().map(|file| file.pre16mib_md5.as_slice())
            .collect::<Vec<_>>();
        let sizes = chunk.iter().map(|file| file.file_size).collect::<Vec<_>>();
        tx.execute(&media_stmt, &[&hashes, &md5s, &sizes])
            .context("写入媒体内容元数据失败")?;
    }
    tx.commit().context("提交媒体索引事务失败")
}

/// 读取可空 SHA-256 并检查其长度.
fn optional_hash(value: Option<Vec<u8>>) -> Result<Option<Sha256Data>> {
    value.map(|bytes| bytes.try_into()
        .map_err(|_| anyhow::anyhow!("SHA-256 必须为 32 字节"))).transpose()
}

/// 读取可空 MD5 并检查其长度.
fn optional_md5(value: Option<Vec<u8>>) -> Result<Option<Md5Data>> {
    value.map(|bytes| bytes.try_into()
        .map_err(|_| anyhow::anyhow!("MD5 必须为 16 字节"))).transpose()
}
