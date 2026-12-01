
// library/src/kg/index.rs
// 提供媒体目录扫描, 路径同步和并行媒体哈希索引逻辑.

use std::{
    collections::VecDeque,
    fs,
    io::Read,
    path::{Component, Path},
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex,
    },
    thread,
    time::SystemTime,
};

use anyhow::{Context, Result, bail};
use chrono::{DateTime, Utc};
use md5::{Digest as _, Md5};
use postgres::{Client, Row};
use sha2::Sha256;

use super::{
    logical_path::{self, LogicalPath, MediaFolder, MediaFolders},
    utils::{self, Md5Data, Sha256Data},
};

/// 单个数据库批次的最大记录数.
const DB_BATCH_SIZE: usize = 1000;
/// 并行哈希的最大线程数.
const MAX_HASH_THREADS: usize = 8;
/// 前缀 MD5 参与计算的字节数.
const MD5_PREFIX_BYTES: u64 = 16 * 1024 * 1024;
/// 任务内部的取消错误标识.
#[derive(Debug)]
pub struct IndexCancelled;

impl std::fmt::Display for IndexCancelled {
    /// 格式化索引任务取消错误.
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("media index task cancelled")
    }
}

impl std::error::Error for IndexCancelled {}

/// 表示媒体索引阶段.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IndexPhase {
    /// 正在递归读取媒体目录.
    Scanning,
    /// 正在同步路径数据库记录.
    SyncingPaths,
    /// 正在读取媒体并计算哈希.
    Hashing,
    /// 正在写入哈希数据库记录.
    WritingHashes,
}

/// 保存可展示的媒体索引进度.
#[derive(Debug, Clone)]
pub struct IndexProgress {
    /// 当前索引阶段.
    pub phase: IndexPhase,
    /// 当前处理的文件夹标识.
    pub folder_id: Option<String>,
    /// 当前处理的逻辑相对路径.
    pub related_path: Option<String>,
    /// 当前阶段已处理项目数.
    pub completed: u64,
    /// 当前阶段待处理项目数.
    pub total: u64,
    /// 已读取的媒体字节数.
    pub bytes_processed: u64,
    /// 路径扫描发现的文件数.
    pub paths_scanned: u64,
    /// 数据库新增或更新的路径数.
    pub paths_synced: u64,
    /// 已删除的过期路径数.
    pub paths_deleted: u64,
    /// 成功计算哈希的媒体数.
    pub hashes_succeeded: u64,
    /// 处理失败的媒体数.
    pub hashes_failed: u64,
    /// 当前事件的失败描述.
    pub failure: Option<IndexFailure>,
}

impl Default for IndexProgress {
    /// 创建初始的媒体索引进度.
    fn default() -> Self {
        Self {
            phase: IndexPhase::Scanning,
            folder_id: None,
            related_path: None,
            completed: 0,
            total: 0,
            bytes_processed: 0,
            paths_scanned: 0,
            paths_synced: 0,
            paths_deleted: 0,
            hashes_succeeded: 0,
            hashes_failed: 0,
            failure: None,
        }
    }
}

/// 描述单个媒体索引失败.
#[derive(Debug, Clone, serde::Serialize)]
pub struct IndexFailure {
    /// 失败媒体所在的文件夹标识.
    pub folder_id: String,
    /// 失败媒体的逻辑相对路径.
    pub related_path: String,
    /// 不包含宿主机绝对路径的错误摘要.
    pub message: String,
}

impl std::fmt::Display for IndexFailure {
    /// 格式化单个媒体索引失败.
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for IndexFailure {}

/// 保存路径同步的统计结果.
#[derive(Debug, Default, Clone)]
pub struct PathSyncSummary {
    /// 扫描发现的普通文件总数.
    pub paths_scanned: u64,
    /// 数据库新增或更新的路径数.
    pub paths_synced: u64,
    /// 数据库删除的过期路径数.
    pub paths_deleted: u64,
}

/// 保存哈希索引的统计结果.
#[derive(Debug, Default, Clone)]
pub struct HashSummary {
    /// 本次媒体索引使用的并行 worker 数.
    pub worker_count: u64,
    /// 成功计算并写入的媒体数量.
    pub hashes_succeeded: u64,
    /// 失败媒体数量.
    pub hashes_failed: u64,
    /// 有限数量的失败详情.
    pub failures: Vec<IndexFailure>,
}

/// 保存已扫描媒体文件的逻辑地址和文件系统元数据.
struct ScannedPath {
    /// 文件在数据库中的逻辑地址.
    logical: LogicalPath,
    /// 文件当前字节数.
    file_size: i64,
    /// 文件系统提供的最后修改时间.
    edited_time: Option<SystemTime>,
    /// 文件系统提供的创建时间.
    created_time: Option<SystemTime>,
}

/// 保存数据库中的媒体路径和现有哈希字段.
struct MediaCandidate {
    /// 文件在数据库中的逻辑地址.
    logical: LogicalPath,
    /// Path 表记录的文件大小.
    path_size: i64,
    /// Path File 表中已有的 SHA-256.
    file_sha256: Option<Sha256Data>,
    /// Media File 表中已有的前缀 MD5.
    pre16mib_md5: Option<Md5Data>,
    /// Media File 表中已有的内容大小.
    media_size: Option<i64>,
}

/// 保存已计算完成并可写入数据库的媒体哈希.
struct IndexedMedia {
    /// 文件在数据库中的逻辑地址.
    logical: LogicalPath,
    /// 文件 SHA-256.
    file_sha256: Sha256Data,
    /// 文件前缀 MD5.
    pre16mib_md5: Md5Data,
    /// 文件字节数.
    file_size: i64,
}

/// 递归扫描指定文件夹并原子同步路径表.
pub fn scan_and_sync(
    db: &mut Client,
    folders: &MediaFolders,
    folder_ids: &[String],
    cancelled: &(dyn Fn() -> bool + Sync),
    report: &(dyn Fn(IndexProgress) + Sync),
) -> Result<PathSyncSummary> {
    let mut scans = Vec::with_capacity(folder_ids.len());
    let mut scanned = 0u64;
    for folder_id in folder_ids {
        check_cancelled(cancelled)?;
        let folder = folders.get(folder_id)
            .with_context(|| format!("folder ID is not configured: {folder_id}"))?;
        let files = scan_folder(folder, cancelled, &mut scanned, report)?;
        scans.push((folder, files));
    }
    check_cancelled(cancelled)?;

    let paths_scanned = scanned;
    let mut progress = IndexProgress {
        phase: IndexPhase::SyncingPaths,
        paths_scanned,
        total: paths_scanned,
        ..IndexProgress::default()
    };
    report(progress.clone());
    let mut tx = db.transaction().context("starting path synchronization transaction failed")?;
    let upsert = tx.prepare(utils::sql!("path/upsert_paths.sql"))
        .context("preparing path metadata upsert failed")?;
    let delete = tx.prepare(utils::sql!("path/delete_stale.sql"))
        .context("preparing stale path deletion failed")?;
    let mut summary = PathSyncSummary { paths_scanned, ..PathSyncSummary::default() };

    for (folder, files) in &scans {
        check_cancelled(cancelled)?;
        let ids = files.iter().map(|file| file.logical.folder_id.as_str()).collect::<Vec<_>>();
        let paths = files.iter().map(|file| file.logical.related_path.as_str()).collect::<Vec<_>>();
        let sizes = files.iter().map(|file| file.file_size).collect::<Vec<_>>();
        let edited = files.iter().map(|file| file.edited_time.map(DateTime::<Utc>::from))
            .collect::<Vec<_>>();
        let created = files.iter().map(|file| file.created_time.map(DateTime::<Utc>::from))
            .collect::<Vec<_>>();

        for start in (0..files.len()).step_by(DB_BATCH_SIZE) {
            check_cancelled(cancelled)?;
            let end = (start + DB_BATCH_SIZE).min(files.len());
            summary.paths_synced += tx.execute(&upsert, &[
                &&ids[start..end], &&paths[start..end], &&sizes[start..end],
                &&edited[start..end], &&created[start..end],
            ]).with_context(|| format!("writing paths for folder ID {} failed", folder.id))?;
        }
        check_cancelled(cancelled)?;
        summary.paths_deleted += tx.execute(&delete, &[&folder.id, &paths])
            .with_context(|| format!("deleting stale paths for folder ID {} failed", folder.id))?;
    }
    check_cancelled(cancelled)?;
    tx.commit().context("committing path synchronization transaction failed")?;
    progress.paths_synced = summary.paths_synced;
    progress.paths_deleted = summary.paths_deleted;
    progress.completed = summary.paths_scanned;
    progress.failure = None;
    report(progress);
    Ok(summary)
}

/// 读取候选媒体并行计算哈希, 隔离单文件失败.
pub fn hash_and_sync(
    db: &mut Client,
    folders: &MediaFolders,
    folder_ids: &[String],
    cancelled: &(dyn Fn() -> bool + Sync),
    report: &(dyn Fn(IndexProgress) + Sync),
) -> Result<HashSummary> {
    check_cancelled(cancelled)?;
    let rows = db.query(
        utils::sql!("media/select_index_candidates.sql"),
        &[&folder_ids],
    ).context("querying media index candidates failed")?;
    let candidates = rows.iter().map(read_candidate).collect::<Result<Vec<_>>>()?;
    let total = candidates.len() as u64;
    let progress = IndexProgress {
        phase: IndexPhase::Hashing,
        total,
        ..IndexProgress::default()
    };
    report(progress);
    if candidates.is_empty() {
        return Ok(HashSummary::default());
    }

    let thread_count = thread::available_parallelism()
        .context("reading available thread count failed")?.get()
        .min(MAX_HASH_THREADS).min(candidates.len());
    let queue = Mutex::new(candidates.into_iter().enumerate().collect::<VecDeque<_>>());
    let results = Mutex::new(Vec::new());
    let completed = AtomicU64::new(0);
    let bytes_processed = AtomicU64::new(0);
    thread::scope(|scope| -> Result<()> {
        let mut handles = Vec::with_capacity(thread_count);
        for _ in 0..thread_count {
            let queue = &queue;
            let results = &results;
            let completed = &completed;
            let bytes_processed = &bytes_processed;
            handles.push(thread::Builder::new().spawn_scoped(scope, move || -> Result<()> {
                let mut buffer = vec![0u8; utils::FILE_BUFFER_SIZE];
                loop {
                    if cancelled() {
                        break;
                    }
                    let next = queue.lock()
                        .map_err(|_| anyhow::anyhow!("media index work queue lock failed"))?
                        .pop_front();
                    let Some((index, candidate)) = next else { break; };
                    let folder_id = candidate.logical.folder_id.clone();
                    let related_path = candidate.logical.related_path.clone();
                    let result = index_candidate(
                        candidate,
                        folders,
                        &mut buffer,
                        cancelled,
                        |count| {
                            let bytes = bytes_processed.fetch_add(count, Ordering::Relaxed) + count;
                            report(IndexProgress {
                                phase: IndexPhase::Hashing,
                                folder_id: Some(folder_id.clone()),
                                related_path: Some(related_path.clone()),
                                total,
                                completed: completed.load(Ordering::Relaxed),
                                bytes_processed: bytes,
                                ..IndexProgress::default()
                            });
                        },
                    );
                    let failure = result.as_ref().err()
                        .and_then(|error| error.downcast_ref::<IndexFailure>())
                        .cloned();
                    results.lock().map_err(|_| anyhow::anyhow!("media index result lock failed"))?
                        .push((index, result));
                    let done = completed.fetch_add(1, Ordering::Relaxed) + 1;
                    let event_folder = failure.as_ref().map_or_else(
                        || folder_id.clone(),
                        |error| error.folder_id.clone(),
                    );
                    let event_path = failure.as_ref().map_or_else(
                        || related_path.clone(),
                        |error| error.related_path.clone(),
                    );
                    report(IndexProgress {
                        phase: IndexPhase::Hashing,
                        folder_id: Some(event_folder),
                        related_path: Some(event_path),
                        completed: done,
                        total,
                        bytes_processed: bytes_processed.load(Ordering::Relaxed),
                        hashes_failed: if failure.is_some() { 1 } else { 0 },
                        failure,
                        ..IndexProgress::default()
                    });
                }
                Ok(())
            }).context("starting media hash worker failed")?);
        }
        for handle in handles {
            handle.join()
                .map_err(|_| anyhow::anyhow!("media hash worker exited unexpectedly"))??;
        }
        Ok(())
    })?;
    check_cancelled(cancelled)?;

    let mut results = results.into_inner()
        .map_err(|_| anyhow::anyhow!("media index result lock failed"))?;
    results.sort_unstable_by_key(|(index, _)| *index);
    let mut indexed = Vec::new();
    let mut failures = Vec::new();
    for (_, result) in results {
        match result {
            Ok(record) => indexed.push(record),
            Err(error) if error.downcast_ref::<IndexCancelled>().is_some() => {
                return Err(anyhow::Error::new(IndexCancelled));
            }
            Err(error) => {
                let (folder_id, related_path) = error
                    .downcast_ref::<IndexFailure>()
                    .map(|failure| (failure.folder_id.clone(), failure.related_path.clone()))
                    .unwrap_or_else(|| ("unknown".to_owned(), "unknown".to_owned()));
                let message = error.downcast_ref::<IndexFailure>()
                    .map(|failure| failure.message.clone())
                    .unwrap_or_else(|| error.to_string());
                failures.push(IndexFailure { folder_id, related_path, message });
            }
        }
    }
    check_cancelled(cancelled)?;

    let mut progress = IndexProgress {
        phase: IndexPhase::WritingHashes,
        completed: 0,
        total: indexed.len() as u64,
        bytes_processed: bytes_processed.load(Ordering::Relaxed),
        hashes_failed: failures.len() as u64,
        ..IndexProgress::default()
    };
    report(progress.clone());
    write_indexed(db, &indexed, cancelled, report, &mut progress)?;
    Ok(HashSummary {
        worker_count: thread_count as u64,
        hashes_succeeded: indexed.len() as u64,
        hashes_failed: failures.len() as u64,
        failures,
    })
}

/// 扫描一个根目录并为发现的文件实时报告进度.
fn scan_folder(
    folder: &MediaFolder,
    cancelled: &(dyn Fn() -> bool + Sync),
    scanned: &mut u64,
    report: &(dyn Fn(IndexProgress) + Sync),
) -> Result<Vec<ScannedPath>> {
    if !folder.root.is_dir() {
        bail!("media root does not exist or is not a directory: {}", folder.root.display());
    }
    let mut pending = vec![folder.root.clone()];
    let mut files = Vec::new();
    while let Some(directory) = pending.pop() {
        check_cancelled(cancelled)?;
        let entries = fs::read_dir(&directory)
            .with_context(|| format!("reading directory failed: {}", directory.display()))?;
        for entry in entries {
            check_cancelled(cancelled)?;
            let entry = entry.with_context(|| format!("reading directory entry failed: {}", directory.display()))?;
            let path = entry.path();
            let file_type = entry.file_type()
                .with_context(|| format!("reading file type failed: {}", path.display()))?;
            if file_type.is_dir() {
                pending.push(path);
                continue;
            }
            if !file_type.is_file() {
                continue;
            }

            let metadata = entry.metadata()
                .with_context(|| format!("reading file metadata failed: {}", path.display()))?;
            let relative = path.strip_prefix(&folder.root)
                .with_context(|| format!("file is outside media root: {}", path.display()))?;
            let related_path = relative_path_text(relative)?;
            let logical = LogicalPath {
                folder_id: folder.id.clone(),
                related_path,
            };
            files.push(ScannedPath {
                logical: logical.clone(),
                file_size: i64::try_from(metadata.len())
                    .with_context(|| format!("file size exceeds database range: {}", path.display()))?,
                edited_time: metadata.modified().ok(),
                created_time: metadata.created().ok(),
            });
            *scanned += 1;
            report(IndexProgress {
                phase: IndexPhase::Scanning,
                folder_id: Some(logical.folder_id),
                related_path: Some(logical.related_path),
                paths_scanned: *scanned,
                completed: *scanned,
                ..IndexProgress::default()
            });
        }
    }
    files.sort_unstable_by(|left, right| {
        left.logical.related_path.cmp(&right.logical.related_path)
    });
    Ok(files)
}

/// 将本机相对路径转换为数据库要求的 UTF-8 正斜杠格式.
fn relative_path_text(path: &Path) -> Result<String> {
    let mut parts = Vec::new();
    for component in path.components() {
        match component {
            Component::Normal(value) => parts.push(
                value.to_str().context("path contains non-UTF-8 file name")?
            ),
            _ => bail!("scan result contains a non-normal relative path: {}", path.display()),
        }
    }
    let value = parts.join("/");
    logical_path::validate_related_path(&value)
        .with_context(|| format!("file path is not a valid logical path: {}", path.display()))
}

/// 将数据库行转换为具有可空哈希字段的媒体候选.
fn read_candidate(row: &Row) -> Result<MediaCandidate> {
    let folder_id: String = row.try_get(0).context("reading folder ID failed")?;
    let related_path: String = row.try_get(1).context("reading related path failed")?;
    let path_size: i64 = row.try_get(2).context("reading path file size failed")?;
    let file_sha256 = optional_hash(row.try_get(3).context("reading path SHA-256 failed")?)?;
    let pre16mib_md5 = optional_md5(row.try_get(4).context("reading media MD5 failed")?)?;
    let media_size = row.try_get(5).context("reading media file size failed")?;
    if path_size < 0 {
        bail!("path file size cannot be negative: {folder_id}/{related_path}");
    }
    Ok(MediaCandidate {
        logical: LogicalPath { folder_id, related_path },
        path_size,
        file_sha256,
        pre16mib_md5,
        media_size,
    })
}

/// 处理单个媒体文件并将可恢复失败限制在该文件.
fn index_candidate(
    candidate: MediaCandidate,
    folders: &MediaFolders,
    buffer: &mut [u8],
    cancelled: &(dyn Fn() -> bool + Sync),
    on_bytes: impl FnMut(u64),
) -> Result<IndexedMedia> {
    let logical = candidate.logical.clone();
    let result = index_candidate_inner(candidate, folders, buffer, cancelled, on_bytes);
    result.map_err(|error| {
        if error.downcast_ref::<IndexCancelled>().is_some() {
            return anyhow::Error::new(IndexCancelled);
        }
        anyhow::Error::new(IndexFailure {
            folder_id: logical.folder_id,
            related_path: logical.related_path,
            message: error.to_string(),
        })
    })
}

/// 计算媒体哈希并验证数据库记录和实际文件保持一致.
fn index_candidate_inner(
    candidate: MediaCandidate,
    folders: &MediaFolders,
    buffer: &mut [u8],
    cancelled: &(dyn Fn() -> bool + Sync),
    on_bytes: impl FnMut(u64),
) -> Result<IndexedMedia> {
    check_cancelled(cancelled)?;
    let path = folders.to_absolute(&candidate.logical)?;
    if candidate.media_size.is_some_and(|size| size != candidate.path_size) {
        bail!("Path and Media File sizes do not match");
    }
    if candidate.pre16mib_md5.is_some() && candidate.media_size.is_none() {
        bail!("Media File has an MD5 but no file size");
    }
    let (file_sha256, pre16mib_md5, file_size) = match (
        candidate.file_sha256,
        candidate.pre16mib_md5,
        candidate.media_size,
    ) {
        (Some(hash), Some(md5), Some(size)) => (hash, md5, size),
        (None, _, _) => {
            let (hash, md5, size) = hash_file_controlled(
                &path, buffer, cancelled, on_bytes,
            )?;
            if size != candidate.path_size {
                bail!("file size does not match the Path table");
            }
            (hash, md5, size)
        }
        (Some(hash), md5, _) => {
            let (calculated_md5, size) = match md5 {
                Some(md5) => (md5, candidate.path_size),
                None => hash_prefix_md5_controlled(&path, buffer, cancelled, on_bytes)?,
            };
            if size != candidate.path_size {
                bail!("file size does not match the Path table");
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

/// 流式计算 SHA-256 和前缀 MD5, 支持取消并确认文件未变化.
fn hash_file_controlled(
    path: &Path,
    buffer: &mut [u8],
    cancelled: &(dyn Fn() -> bool + Sync),
    mut on_bytes: impl FnMut(u64),
) -> Result<(Sha256Data, Md5Data, i64)> {
    let mut file = fs::File::open(path).context("opening file failed")?;
    let before = file.metadata().context("reading file metadata failed")?;
    if !before.is_file() || before.len() == 0 {
        bail!("path is not a non-empty regular file");
    }
    let size = i64::try_from(before.len()).context("file size exceeds database bigint range")?;
    let mut sha256 = Sha256::new();
    let mut md5 = Md5::new();
    let mut remaining = MD5_PREFIX_BYTES;
    let mut total = 0u64;
    loop {
        check_cancelled(cancelled)?;
        let count = file.read(buffer).context("reading file failed")?;
        if count == 0 {
            break;
        }
        sha256.update(&buffer[..count]);
        let prefix_count = remaining.min(count as u64) as usize;
        md5.update(&buffer[..prefix_count]);
        remaining -= prefix_count as u64;
        total += count as u64;
        on_bytes(count as u64);
    }
    let after = file.metadata().context("reading file metadata again failed")?;
    if total != before.len()
        || after.len() != before.len()
        || before.modified()? != after.modified()?
    {
        bail!("file changed while hashing");
    }
    Ok((sha256.finalize().into(), md5.finalize().into(), size))
}

/// 只计算文件前 16 MiB 的 MD5, 支持取消并确认文件未变化.
fn hash_prefix_md5_controlled(
    path: &Path,
    buffer: &mut [u8],
    cancelled: &(dyn Fn() -> bool + Sync),
    mut on_bytes: impl FnMut(u64),
) -> Result<(Md5Data, i64)> {
    let mut file = fs::File::open(path).context("opening file failed")?;
    let before = file.metadata().context("reading file metadata failed")?;
    if !before.is_file() || before.len() == 0 {
        bail!("path is not a non-empty regular file");
    }
    let size = i64::try_from(before.len()).context("file size exceeds database bigint range")?;
    let mut remaining = MD5_PREFIX_BYTES;
    let mut digest = Md5::new();
    while remaining > 0 {
        check_cancelled(cancelled)?;
        let limit = buffer.len().min(remaining as usize);
        let count = file.read(&mut buffer[..limit]).context("reading file failed")?;
        if count == 0 {
            break;
        }
        digest.update(&buffer[..count]);
        remaining -= count as u64;
        on_bytes(count as u64);
    }
    let after = file.metadata().context("reading file metadata again failed")?;
    if after.len() != before.len() || before.modified()? != after.modified()? {
        bail!("file changed while calculating prefix MD5");
    }
    Ok((digest.finalize().into(), size))
}

/// 在一个事务内批量写入成功媒体的路径哈希和内容元数据.
fn write_indexed(
    db: &mut Client,
    indexed: &[IndexedMedia],
    cancelled: &(dyn Fn() -> bool + Sync),
    report: &(dyn Fn(IndexProgress) + Sync),
    progress: &mut IndexProgress,
) -> Result<()> {
    if indexed.is_empty() {
        return Ok(());
    }
    let mut tx = db.transaction().context("starting media index transaction failed")?;
    let path_stmt = tx.prepare(utils::sql!("media/upsert_path_hashes.sql"))
        .context("preparing path SHA-256 upsert failed")?;
    let media_stmt = tx.prepare(utils::sql!("media/upsert_media_files.sql"))
        .context("preparing media metadata upsert failed")?;
    for (batch_index, chunk) in indexed.chunks(DB_BATCH_SIZE).enumerate() {
        check_cancelled(cancelled)?;
        let folder_ids = chunk.iter().map(|file| file.logical.folder_id.clone())
            .collect::<Vec<_>>();
        let paths = chunk.iter().map(|file| file.logical.related_path.clone())
            .collect::<Vec<_>>();
        let hashes = chunk.iter().map(|file| file.file_sha256.as_slice())
            .collect::<Vec<_>>();
        tx.execute(&path_stmt, &[&folder_ids, &paths, &hashes])
            .context("writing path SHA-256 failed")?;
        let md5s = chunk.iter().map(|file| file.pre16mib_md5.as_slice())
            .collect::<Vec<_>>();
        let sizes = chunk.iter().map(|file| file.file_size).collect::<Vec<_>>();
        tx.execute(&media_stmt, &[&hashes, &md5s, &sizes])
            .context("writing media content metadata failed")?;
        progress.completed = ((batch_index + 1) * DB_BATCH_SIZE).min(indexed.len()) as u64;
        progress.hashes_succeeded = progress.completed;
        report(progress.clone());
    }
    check_cancelled(cancelled)?;
    tx.commit().context("committing media index transaction failed")
}

/// 读取可空 SHA-256 并检查其长度.
fn optional_hash(value: Option<Vec<u8>>) -> Result<Option<Sha256Data>> {
    value.map(|bytes| bytes.try_into()
        .map_err(|_| anyhow::anyhow!("SHA-256 must contain 32 bytes"))).transpose()
}

/// 读取可空 MD5 并检查其长度.
fn optional_md5(value: Option<Vec<u8>>) -> Result<Option<Md5Data>> {
    value.map(|bytes| bytes.try_into()
        .map_err(|_| anyhow::anyhow!("MD5 must contain 16 bytes"))).transpose()
}

/// 检查任务取消信号并以明确类型中止处理.
fn check_cancelled(cancelled: &(dyn Fn() -> bool + Sync)) -> Result<()> {
    if cancelled() {
        bail!(IndexCancelled);
    }
    Ok(())
}
