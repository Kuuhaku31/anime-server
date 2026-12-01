
// tools/bin/qb.rs
// 同步 qBittorrent 快照, 种子文件和逻辑路径哈希.

use std::fs;
use std::path::PathBuf;
use std::time::{Instant, SystemTime};

use anyhow::{Context, Result, bail};
use chrono::{DateTime, Utc};
use indicatif::{MultiProgress, ProgressBar, ProgressStyle};
use postgres::{Client, Row};
use reqwest::blocking::Client as HttpClient;
use serde_json::Value;
use url::Url;

use anime_tool::kg::{
    logical_path::{self, LogicalPath, MediaFolders},
    utils::{self, FILE_BUFFER_SIZE, Sha256Data},
};

/// 限制单次数据库请求的记录数.
const DB_BATCH_SIZE: usize = 1000;

/// 表示 qBittorrent 中一个种子及其文件列表.
struct QbTorrent {
    /// 固定长度的 v1 info hash.
    hash_v1: [u8; 20],
    /// qBittorrent 显示的种子名称.
    title: String,
    /// qBittorrent 中的分类.
    category: String,
    /// 导出的原始 torrent 文件内容.
    contents: Vec<u8>,
    /// 种子中的有效相对文件路径.
    files: Vec<QbFile>,
}

/// 表示 qBittorrent 中一个文件及其本机逻辑路径映射.
struct QbFile {
    /// 种子内使用正斜杠分隔的相对路径.
    relative_path: String,
    /// qBittorrent 返回的文件绝对路径.
    absolute_path: String,
    /// 已匹配的数据库逻辑路径.
    logical: Option<LogicalPath>,
    /// 当前主机可读取的文件路径.
    local_path: Option<PathBuf>,
    /// qBittorrent API 返回的字节数.
    file_size: i64,
    /// 路径无法映射时的原因.
    mapping_error: Option<String>,
}

/// 表示第一阶段读取的种子文件和已有哈希.
#[derive(Clone)]
struct FileRecord {
    /// 所属种子的 v1 info hash.
    torrent_hash_v1: [u8; 20],
    /// 种子内的相对路径.
    relative_path: String,
    /// qBittorrent API 返回的文件大小.
    file_size: i64,
    /// 对应的数据库逻辑路径.
    logical: Option<LogicalPath>,
    /// 当前主机可读取的文件路径.
    local_path: Option<PathBuf>,
    /// Path File 或 Torrent File 中已有的 SHA-256.
    file_sha256: Option<Sha256Data>,
    /// 文件系统提供的最后修改时间.
    edited_time: Option<SystemTime>,
    /// 文件系统提供的创建时间.
    created_time: Option<SystemTime>,
}

/// 汇总本机文件检查和哈希处理的结果.
struct ProcessedFiles {
    /// 可写入路径表的文件记录.
    paths: Vec<FileRecord>,
    /// 可写入种子文件哈希的记录.
    hashes: Vec<FileRecord>,
    /// 本机文件检查或哈希计算失败的数量.
    failures: usize,
    /// 成功访问并复用已有哈希的文件数量.
    reused: usize,
    /// 成功访问并新计算哈希的文件数量.
    calculated: usize,
}

/// 同步失败时输出错误链并返回非零退出码.
fn main() {
    let started = Instant::now();
    println!("========== qBittorrent 同步 ==========");
    let result = run();
    println!("总耗时: {:.3} 秒", started.elapsed().as_secs_f64());
    match result {
        Ok(()) => println!("结果: 同步成功"),
        Err(error) => {
            eprintln!("结果: 同步失败 - {error:#}");
            std::process::exit(1);
        }
    }
}

/// 按 API 快照, 哈希复用, 本机路径更新和种子哈希更新执行同步.
fn run() -> Result<()> {
    let (config, folders, http) = timed_stage(1, "读取配置并登录", || {
        let env = utils::EnvConfig::load(false)?;
        let config = env.qb()?;
        let folders = MediaFolders::parse(&env.folder_ids_json()?)?;
        let http = login(&config.qb_url, &config.qb_username, &config.qb_password)?;
        Ok((config, folders, http))
    })?;
    let (torrents, mut failed) = timed_stage(2, "获取种子快照", || {
        fetch_torrents(&http, &config.qb_url, &folders)
    })?;
    let file_count = torrents.iter().map(|torrent| torrent.files.len()).sum::<usize>();
    println!("  种子: {} | 文件: {} | 获取失败: {}", torrents.len(), file_count, failed);

    let (mut db, records) = timed_stage(3, "同步种子并查询已有哈希", || {
        let mut db = utils::connect_postgres(
            &config.pg_host, config.pg_port, &config.pg_user,
            &config.pg_password, &config.pg_db,
        ).context("连接 PostgreSQL 失败")?;
        let records = transaction_1(&mut db, &torrents)?;
        Ok((db, records))
    })?;
    let processed = timed_stage(4, "检查文件并处理哈希", || process_files(records))?;
    failed += processed.failures;
    println!(
        "  已有哈希: {} | 新计算哈希: {} | 文件失败: {}",
        processed.reused, processed.calculated, processed.failures
    );
    timed_stage(5, "写入路径和种子文件哈希", || {
        transaction_2(&mut db, &processed.paths, &processed.hashes)
    })?;

    println!("---------- 同步汇总 ----------");
    println!(
        "种子: {} | 文件哈希记录: {} | 路径记录: {} | 失败: {}",
        torrents.len(), processed.hashes.len(), processed.paths.len(), failed
    );
    if failed > 0 {
        bail!("{failed} 个种子文件无法映射或读取, 其他成功记录已提交");
    }
    Ok(())
}

/// 执行一个同步阶段, 输出开始状态和成功或失败时的耗时.
fn timed_stage<T>(number: u8, name: &str, action: impl FnOnce() -> Result<T>) -> Result<T> {
    println!("[{number}/5] {name} ...");
    let started = Instant::now();
    let result = action();
    let status = if result.is_ok() { "完成" } else { "失败" };
    println!("[{number}/5] {name}: {status}, {:.3} 秒", started.elapsed().as_secs_f64());
    result
}

/// 登录 qBittorrent Web API 并验证登录响应.
fn login(base: &Url, username: &str, password: &str) -> Result<HttpClient> {
    let client = HttpClient::builder().cookie_store(true).build()
        .context("创建 HTTP 客户端失败")?;
    let response = client.post(api_url(base, "auth/login")?)
        .form(&[("username", username), ("password", password)])
        .send().context("请求 qBittorrent 登录失败")?
        .error_for_status().context("qBittorrent 登录返回错误状态")?;
    let status = response.status();
    let body = response.text().context("读取 qBittorrent 登录结果失败")?;
    if status != reqwest::StatusCode::NO_CONTENT
        && !(status == reqwest::StatusCode::OK && body.trim() == "Ok.")
    {
        bail!("qBittorrent 登录被拒绝, HTTP 状态: {status}");
    }
    Ok(client)
}

/// 获取所有种子元数据, 单文件路径映射错误不会中断其他文件.
fn fetch_torrents(
    client: &HttpClient,
    base: &Url,
    folders: &MediaFolders,
) -> Result<(Vec<QbTorrent>, usize)> {
    let progress = progress_bar(0, "获取种子列表")?;
    let values: Vec<Value> = client.get(api_url(base, "torrents/info")?)
        .send().context("获取种子列表失败")?
        .error_for_status().context("种子列表返回错误状态")?
        .json().context("解析种子列表失败")?;
    progress.set_length(values.len() as u64);
    progress.set_message("获取种子文件列表和 torrent 内容");
    let display = MultiProgress::new();
    let progress = display.add(progress);
    let mut torrents = Vec::with_capacity(values.len());
    let mut failures = 0usize;

    for value in values {
        let hash_text = json_string(&value, "infohash_v1")?;
        let hash_v1: [u8; 20] = hex::decode(hash_text)
            .context("解析种子 v1 hash 失败")?
            .try_into()
            .map_err(|_| anyhow::anyhow!("种子 v1 hash 必须为 20 字节: {hash_text}"))?;
        let title = json_string(&value, "name")?.to_owned();
        let category = json_string(&value, "category")?.to_owned();
        let files_json: Vec<Value> = client.get(api_url(base, "torrents/files")?)
            .query(&[("hash", hash_text)])
            .send().with_context(|| format!("获取种子 {hash_text} 的文件列表失败"))?
            .error_for_status().with_context(|| format!("种子 {hash_text} 的文件列表返回错误状态"))?
            .json().with_context(|| format!("解析种子 {hash_text} 的文件列表失败"))?;
        let is_single_file = files_json.len() == 1;
        let base_path = if is_single_file {
            json_string(&value, "content_path")?
        } else {
            json_string(&value, "save_path")?
        };
        let mut files = Vec::with_capacity(files_json.len());
        for file in files_json {
            match parse_qb_file(&file, base_path, is_single_file, folders) {
                Ok(qb_file) => {
                    if let Some(error) = &qb_file.mapping_error {
                        progress.suspend(|| {
                            eprintln!("文件路径映射失败 {}: {error}", qb_file.absolute_path);
                        });
                        failures += 1;
                    }
                    files.push(qb_file);
                }
                Err(error) => {
                    progress.suspend(|| {
                        eprintln!("跳过种子文件: {error:#}");
                    });
                    failures += 1;
                }
            }
        }

        let contents = client.get(api_url(base, "torrents/export")?)
            .query(&[("hash", hash_text)])
            .send().with_context(|| format!("导出种子 {hash_text} 失败"))?
            .error_for_status().with_context(|| format!("种子 {hash_text} 导出返回错误状态"))?
            .bytes().with_context(|| format!("读取种子 {hash_text} 内容失败"))?
            .to_vec();
        if contents.is_empty() {
            bail!("导出的种子 {hash_text} 内容为空");
        }
        torrents.push(QbTorrent { hash_v1, title, category, contents, files });
        progress.inc(1);
    }
    progress.finish_with_message("种子信息获取完成");
    Ok((torrents, failures))
}

/// 解析单个 qBittorrent 文件并尽可能关联已配置的媒体根目录.
fn parse_qb_file(
    value: &Value,
    base_path: &str,
    is_single_file: bool,
    folders: &MediaFolders,
) -> Result<QbFile> {
    let relative_path = json_string(value, "name")?.to_owned();
    logical_path::validate_related_path(&relative_path)
        .context("种子文件相对路径无效")?;
    let file_size = value.get("size").and_then(Value::as_i64)
        .context("种子文件大小必须是 int64")?;
    if file_size < 0 {
        bail!("种子文件大小不能为负: {relative_path}");
    }
    let absolute_path = if is_single_file {
        base_path.to_owned()
    } else {
        format!("{}/{}", base_path.trim_end_matches(['/', '\\']), relative_path)
    };
    let (logical, local_path, mapping_error) = match folders.from_absolute_text(&absolute_path) {
        Ok(logical) => {
            let local_path = folders.to_absolute(&logical)
                .with_context(|| format!("逻辑路径无法还原为本机路径: {absolute_path}"))?;
            (Some(logical), Some(local_path), None)
        }
        Err(error) => (None, None, Some(format!("{error:#}"))),
    };
    Ok(QbFile {
        relative_path,
        absolute_path,
        logical,
        local_path,
        file_size,
        mapping_error,
    })
}

/// 在事务中更新 qBittorrent 快照并读取两种哈希来源.
fn transaction_1(db: &mut Client, torrents: &[QbTorrent]) -> Result<Vec<FileRecord>> {
    let file_count = torrents.iter().map(|torrent| torrent.files.len()).sum::<usize>();
    let progress = progress_bar(torrents.len() + file_count * 2, "数据库阶段 1")?;
    let mut tx = db.transaction().context("开始第一阶段事务失败")?;
    let ins_in_qb = tx.prepare(include_str!("../sql/qb/insert_in_qb.sql"))?;
    let ins_torrent = tx.prepare(include_str!("../sql/qb/upsert_torrent.sql"))?;
    let ins_files = tx.prepare(include_str!("../sql/qb/insert_torrent_files.sql"))?;
    let del_stale = tx.prepare(include_str!("../sql/qb/delete_stale_torrent_files.sql"))?;
    let select_hashes = tx.prepare(include_str!("../sql/qb/select_path_hashes.sql"))?;
    tx.execute(include_str!("../sql/qb/clear_in_qb.sql"), &[])
        .context("清空 in_qb 失败")?;

    let mut records = Vec::with_capacity(file_count);
    for torrent in torrents {
        let hash = torrent.hash_v1.as_slice();
        tx.execute(&ins_in_qb, &[&hash]).context("写入 in_qb 失败")?;
        tx.execute(&ins_torrent, &[
            &hash, &torrent.title, &torrent.category, &torrent.contents,
        ]).context("更新 torrent 失败")?;
        progress.inc(1);

        let relative_paths = torrent.files.iter()
            .map(|file| file.relative_path.clone()).collect::<Vec<_>>();
        tx.execute(&del_stale, &[&hash, &relative_paths])
            .context("删除已不存在的 torrent_file 记录失败")?;
        for chunk in torrent.files.chunks(DB_BATCH_SIZE) {
            let paths = chunk.iter().map(|file| file.relative_path.clone()).collect::<Vec<_>>();
            let sizes = chunk.iter().map(|file| file.file_size).collect::<Vec<_>>();
            tx.execute(&ins_files, &[&hash, &paths, &sizes])
                .context("更新 torrent_file 路径和大小失败")?;
            let hashes = chunk.iter().map(|_| hash).collect::<Vec<_>>();
            let folders = chunk.iter().map(|file| file.logical.as_ref()
                .map(|logical| logical.folder_id.clone())).collect::<Vec<_>>();
            let logical_paths = chunk.iter().map(|file| file.logical.as_ref()
                .map(|logical| logical.related_path.clone())).collect::<Vec<_>>();
            let rows = tx.query(&select_hashes, &[
                &hashes, &paths, &folders, &logical_paths,
            ]).context("查询 Torrent File 和 Path File 哈希失败")?;
            if rows.len() != chunk.len() {
                bail!("数据库哈希查询返回数量与种子文件数不一致");
            }
            for (file, row) in chunk.iter().zip(rows) {
                records.push(read_file_record(torrent, file, &row)?);
            }
            progress.inc((chunk.len() * 2) as u64);
        }
    }
    tx.commit().context("提交数据库阶段 1 失败")?;
    progress.finish_with_message("数据库阶段 1 完成");
    Ok(records)
}

/// 按 Path File 优先级解析哈希并建立单文件同步记录.
fn read_file_record(torrent: &QbTorrent, file: &QbFile, row: &Row) -> Result<FileRecord> {
    let torrent_hash = optional_hash(row.try_get(0).context("读取 Torrent File SHA-256 失败")?)?;
    let path_hash = optional_hash(row.try_get(1).context("读取 Path File SHA-256 失败")?)?;
    let selected_hash = match (torrent_hash, path_hash) {
        (Some(torrent_hash), Some(path_hash)) if torrent_hash != path_hash => {
            eprintln!(
                "SHA-256 冲突, 采用 Path File: {}/{}",
                file.logical.as_ref().map_or("unmapped", |path| path.folder_id.as_str()),
                file.logical.as_ref().map_or(file.relative_path.as_str(), |path| path.related_path.as_str())
            );
            Some(path_hash)
        }
        (_, Some(path_hash)) => Some(path_hash),
        (Some(torrent_hash), None) => Some(torrent_hash),
        (None, None) => None,
    };
    Ok(FileRecord {
        torrent_hash_v1: torrent.hash_v1,
        relative_path: file.relative_path.clone(),
        file_size: file.file_size,
        logical: file.logical.clone(),
        local_path: file.local_path.clone(),
        file_sha256: selected_hash,
        edited_time: None,
        created_time: None,
    })
}

/// 复用已有哈希或只计算缺失的 SHA-256, 并收集成功可写入的路径.
fn process_files(records: Vec<FileRecord>) -> Result<ProcessedFiles> {
    let display = MultiProgress::new();
    let progress = display.add(progress_bar(records.len(), "处理种子文件哈希")?);
    let bytes = display.add(progress_bar(0, "计算文件 SHA-256")?);
    bytes.set_style(ProgressStyle::with_template(
        "{spinner:.green} [{elapsed_precise}] {msg} [{bar:30.cyan/blue}] {bytes}/{total_bytes} {bytes_per_sec} ETA {eta}",
    )?);
    let mut buffer = vec![0u8; FILE_BUFFER_SIZE];
    let mut paths = Vec::new();
    let mut hashes = Vec::new();
    let mut failures = 0usize;
    let mut reused = 0usize;
    let mut calculated = 0usize;

    for mut record in records {
        if record.logical.is_none() {
            if record.file_sha256.is_some() {
                hashes.push(record);
            }
            progress.inc(1);
            continue;
        }
        let Some(path) = record.local_path.as_ref() else {
            if record.file_sha256.is_none() {
                failures += 1;
            } else {
                hashes.push(record);
            }
            progress.inc(1);
            continue;
        };

        let metadata = match fs::metadata(path) {
            Ok(metadata) if metadata.is_file()
                && u64::try_from(record.file_size).ok() == Some(metadata.len()) => metadata,
            Ok(_) => {
                eprintln!("本机文件大小或类型与 qBittorrent 不一致: {}", path.display());
                failures += 1;
                progress.inc(1);
                if record.file_sha256.is_some() {
                    hashes.push(record);
                }
                continue;
            }
            Err(error) => {
                eprintln!("无法访问本机文件 {}: {error}", path.display());
                failures += 1;
                progress.inc(1);
                if record.file_sha256.is_some() {
                    hashes.push(record);
                }
                continue;
            }
        };
        if record.file_sha256.is_none() {
            match utils::hash_file_sha256(path, &mut buffer, &bytes) {
                Ok((hash, size, created_time)) => {
                    if size != record.file_size {
                        eprintln!("文件读取大小与 qBittorrent 不一致: {}", path.display());
                        failures += 1;
                        progress.inc(1);
                        continue;
                    }
                    record.file_sha256 = Some(hash);
                    record.created_time = created_time.or_else(|| metadata.created().ok());
                    calculated += 1;
                }
                Err(error) => {
                    eprintln!("计算 SHA-256 失败 {}: {error:#}", path.display());
                    failures += 1;
                    progress.inc(1);
                    continue;
                }
            }
        } else {
            record.created_time = metadata.created().ok();
            reused += 1;
        }
        record.edited_time = metadata.modified().ok();
        paths.push(record.clone());
        hashes.push(record);
        progress.inc(1);
    }
    bytes.finish_and_clear();
    progress.finish_with_message("种子文件哈希处理完成");
    Ok(ProcessedFiles { paths, hashes, failures, reused, calculated })
}

/// 在第二阶段事务中写入逻辑路径, 路径哈希和 Torrent File 哈希.
fn transaction_2(
    db: &mut Client,
    paths: &[FileRecord],
    hashes: &[FileRecord],
) -> Result<()> {
    let mut tx = db.transaction().context("开始第二阶段事务失败")?;
    let path_stmt = tx.prepare(include_str!("../sql/qb/upsert_logical_paths.sql"))?;
    let path_hash_stmt = tx.prepare(include_str!("../sql/qb/upsert_logical_path_hashes.sql"))?;
    let torrent_hash_stmt = tx.prepare(include_str!("../sql/qb/update_torrent_file_hashes.sql"))?;
    for chunk in paths.chunks(DB_BATCH_SIZE) {
        let folder_ids = chunk.iter().filter_map(|record| record.logical.as_ref()
            .map(|logical| logical.folder_id.clone())).collect::<Vec<_>>();
        let related_paths = chunk.iter().filter_map(|record| record.logical.as_ref()
            .map(|logical| logical.related_path.clone())).collect::<Vec<_>>();
        let sizes = chunk.iter().map(|record| record.file_size).collect::<Vec<_>>();
        let edited = chunk.iter().map(|record| record.edited_time.map(DateTime::<Utc>::from))
            .collect::<Vec<_>>();
        let created = chunk.iter().map(|record| record.created_time.map(DateTime::<Utc>::from))
            .collect::<Vec<_>>();
        if folder_ids.len() != chunk.len() || related_paths.len() != chunk.len() {
            bail!("路径更新记录缺少逻辑路径");
        }
        tx.execute(&path_stmt, &[
            &folder_ids, &related_paths, &sizes, &edited, &created,
        ]).context("写入逻辑路径元数据失败")?;
        let hashes = chunk.iter().map(|record| record.file_sha256
            .as_ref().map(|hash| hash.as_slice())
            .context("成功路径记录缺少 SHA-256"))
            .collect::<Result<Vec<_>>>()?;
        tx.execute(&path_hash_stmt, &[&folder_ids, &related_paths, &hashes])
            .context("写入 Path File SHA-256 失败")?;
    }

    let mut records = hashes.iter();
    loop {
        let chunk = records.by_ref().take(DB_BATCH_SIZE).collect::<Vec<_>>();
        if chunk.is_empty() {
            break;
        }
        let torrent_hashes = chunk.iter().map(|record| record.torrent_hash_v1.as_slice())
            .collect::<Vec<_>>();
        let paths = chunk.iter().map(|record| record.relative_path.as_str())
            .collect::<Vec<_>>();
        let file_hashes = chunk.iter().map(|record| record.file_sha256
            .as_ref().map(|hash| hash.as_slice())
            .context("Torrent File 更新缺少 SHA-256"))
            .collect::<Result<Vec<_>>>()?;
        if let Some(row) = tx.query_opt(&torrent_hash_stmt, &[
            &torrent_hashes, &paths, &file_hashes,
        ]).context("更新 torrent_file SHA-256 失败")? {
            let missing: String = row.try_get(0)?;
            bail!("更新 torrent_file 时记录不存在: {missing}");
        }
    }
    tx.commit().context("提交第二阶段事务失败")
}

/// 创建 qBittorrent 命令使用的进度条.
fn progress_bar(length: usize, message: &'static str) -> Result<ProgressBar> {
    utils::progress_bar(
        length,
        "{spinner:.green} [{elapsed_precise}] {msg} [{bar:30.cyan/blue}] {pos}/{len} ETA {eta}",
        Some(message),
    )
}

/// 基于配置地址构建 qBittorrent API 地址.
fn api_url(base: &Url, endpoint: &str) -> Result<Url> {
    let mut url = base.clone();
    url.set_query(None);
    url.set_fragment(None);
    let path = format!("{}/api/v2/{endpoint}", base.path().trim_end_matches('/'));
    url.set_path(&path);
    Ok(url)
}

/// 从 JSON 对象读取必需的字符串字段.
fn json_string<'a>(value: &'a Value, key: &str) -> Result<&'a str> {
    value.get(key).and_then(Value::as_str)
        .with_context(|| format!("qBittorrent 响应缺少字符串字段 {key}"))
}

/// 读取可空 SHA-256 并检查其长度.
fn optional_hash(value: Option<Vec<u8>>) -> Result<Option<Sha256Data>> {
    value.map(|bytes| bytes.try_into()
        .map_err(|_| anyhow::anyhow!("SHA-256 必须为 32 字节"))).transpose()
}
