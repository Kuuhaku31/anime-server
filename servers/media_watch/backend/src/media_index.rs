
// servers/media_watch/backend/src/media_index.rs
// 管理唯一运行的媒体扫描和哈希索引任务.

use std::{
    collections::{BTreeMap, HashSet},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::{SystemTime, UNIX_EPOCH},
};

use anyhow::Context;
use anime_tool::kg::{
    index::{self, IndexFailure, IndexPhase, IndexProgress},
    logical_path::MediaFolders,
    utils,
};
use serde::Serialize;
use tokio::task::JoinHandle;

use crate::config::PostgresConfig;

/// 生成当前进程内唯一的媒体索引任务编号.
static NEXT_TASK_ID: AtomicU64 = AtomicU64::new(1);
/// 每个任务最多保留的失败详情数量.
const MAX_FAILURE_DETAILS: usize = 20;
/// 每条任务失败描述允许的最大字符数.
const MAX_FAILURE_LENGTH: usize = 500;

/// 对外公开的媒体索引任务快照.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct MediaIndexSnapshot {
    /// 当前任务唯一标识.
    pub(crate) task_id: String,
    /// 当前任务选择的文件夹标识.
    pub(crate) folder_ids: Vec<String>,
    /// 当前任务状态.
    pub(crate) status: String,
    /// 任务开始时间的 Unix 毫秒数.
    pub(crate) started_at: u64,
    /// 任务结束时间的 Unix 毫秒数.
    pub(crate) finished_at: Option<u64>,
    /// 当前运行阶段.
    pub(crate) phase: String,
    /// 当前处理文件夹标识.
    pub(crate) folder_id: Option<String>,
    /// 当前处理媒体的逻辑相对路径.
    pub(crate) related_path: Option<String>,
    /// 当前阶段已经处理的项目数.
    pub(crate) completed: u64,
    /// 当前阶段需要处理的项目数.
    pub(crate) total: u64,
    /// 已读取的媒体字节数.
    pub(crate) bytes_processed: u64,
    /// 扫描发现的文件数.
    pub(crate) paths_scanned: u64,
    /// 新增或更新的数据库路径数.
    pub(crate) paths_synced: u64,
    /// 删除的过期路径数.
    pub(crate) paths_deleted: u64,
    /// 成功计算并写入的哈希数.
    pub(crate) hashes_succeeded: u64,
    /// 媒体索引失败数.
    pub(crate) hashes_failed: u64,
    /// 有限数量的失败摘要.
    pub(crate) failures: Vec<IndexFailure>,
}

/// 管理当前任务状态, 取消信号和阻塞索引 worker.
pub(crate) struct MediaIndexManager {
    /// 连接媒体索引数据库所需的环境配置.
    postgres: PostgresConfig,
    /// 可供前端选择的媒体文件夹标识.
    folder_ids: Vec<String>,
    /// 最近任务状态快照.
    state: Arc<Mutex<Option<MediaIndexSnapshot>>>,
    /// 当前任务取消标记.
    cancellation: Arc<Mutex<Option<Arc<AtomicBool>>>>,
    /// 保持 worker 句柄以便拒绝并发任务和等待关闭.
    worker: tokio::sync::Mutex<Option<JoinHandle<()>>>,
}

/// 表示任务启动是新建还是已有任务正在运行.
pub(crate) enum StartResult {
    /// 新任务已提交运行.
    Started(MediaIndexSnapshot),
    /// 当前已有活动任务.
    Existing(MediaIndexSnapshot),
}

/// 创建独立媒体索引任务管理器.
impl MediaIndexManager {
    /// 保存数据库配置和授权文件夹, 不在初始化时启动任务.
    pub(crate) fn new(postgres: PostgresConfig, folder_ids: Vec<String>) -> Self {
        Self {
            postgres,
            folder_ids,
            state: Arc::new(Mutex::new(None)),
            cancellation: Arc::new(Mutex::new(None)),
            worker: tokio::sync::Mutex::new(None),
        }
    }

    /// 启动唯一索引任务或返回当前活动任务状态.
    pub(crate) async fn start(&self, selected: Vec<String>) -> anyhow::Result<StartResult> {
        anyhow::ensure!(!selected.is_empty(), "at least one folder ID is required");
        let authorized = self.folder_ids.iter().collect::<HashSet<_>>();
        let mut unique = HashSet::new();
        for folder_id in &selected {
            anyhow::ensure!(authorized.contains(folder_id), "folder ID is not authorized");
            anyhow::ensure!(unique.insert(folder_id), "folder IDs must not contain duplicates");
        }
        let mut worker = self.worker.lock().await;
        if let Some(snapshot) = self.snapshot()? {
            if is_active(&snapshot.status) {
                return Ok(StartResult::Existing(snapshot));
            }
        }
        if let Some(previous) = worker.take() {
            previous.await.context("waiting for previous media index task failed")?;
        }

        let task_id = next_task_id();
        let cancellation = Arc::new(AtomicBool::new(false));
        let initial = MediaIndexSnapshot {
            task_id: task_id.clone(),
            folder_ids: selected.clone(),
            status: "running".to_owned(),
            started_at: unix_millis(),
            finished_at: None,
            phase: "scanning".to_owned(),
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
            failures: Vec::new(),
        };
        *self.state.lock().map_err(|_| anyhow::anyhow!("media index state lock poisoned"))? =
            Some(initial.clone());
        *self.cancellation.lock()
            .map_err(|_| anyhow::anyhow!("media index cancellation lock poisoned"))? =
            Some(cancellation.clone());

        let state = Arc::clone(&self.state);
        let postgres = self.postgres.clone();
        let selected = selected.clone();
        let worker_selected = selected.clone();
        let worker_cancellation = Arc::clone(&cancellation);
        let worker_state = Arc::clone(&state);
        *worker = Some(tokio::spawn(async move {
            let result = tokio::task::spawn_blocking(move || {
                run_index_task(postgres, worker_selected, worker_cancellation, Arc::clone(&worker_state))
            }).await;
            match result {
                Ok(Ok(())) => {}
                Ok(Err(error)) => finish_error(&state, &task_id, &selected, error),
                Err(error) => finish_error(
                    &state, &task_id, &selected, anyhow::anyhow!("media index worker failed: {error}"),
                ),
            }
        }));
        Ok(StartResult::Started(initial))
    }

    /// 返回当前任务快照, 没有任务时返回空值.
    pub(crate) fn snapshot(&self) -> anyhow::Result<Option<MediaIndexSnapshot>> {
        self.state.lock()
            .map(|state| state.clone())
            .map_err(|_| anyhow::anyhow!("media index state lock poisoned"))
    }

    /// 请求取消当前任务并返回更新后的快照.
    pub(crate) fn cancel(&self, task_id: &str) -> anyhow::Result<Option<MediaIndexSnapshot>> {
        let mut state = self.state.lock()
            .map_err(|_| anyhow::anyhow!("media index state lock poisoned"))?;
        let Some(snapshot) = state.as_mut() else { return Ok(None); };
        if snapshot.task_id != task_id {
            return Ok(None);
        }
        if is_active(&snapshot.status) {
            let cancellation = self.cancellation.lock()
                .map_err(|_| anyhow::anyhow!("media index cancellation lock poisoned"))?;
            if let Some(cancellation) = cancellation.as_ref() {
                cancellation.store(true, Ordering::Release);
            }
            snapshot.status = "cancelling".to_owned();
        }
        Ok(Some(snapshot.clone()))
    }

    /// 请求取消活动任务并等待后台阻塞 worker 完全退出.
    pub(crate) async fn shutdown(&self) -> anyhow::Result<()> {
        if let Some(cancellation) = self.cancellation.lock()
            .map_err(|_| anyhow::anyhow!("media index cancellation lock poisoned"))?.as_ref()
        {
            cancellation.store(true, Ordering::Release);
        }
        let worker = self.worker.lock().await.take();
        if let Some(worker) = worker {
            worker.await.context("waiting for media index shutdown failed")?;
        }
        Ok(())
    }
}

/// 在阻塞线程中依次执行路径同步和媒体哈希索引.
fn run_index_task(
    postgres: PostgresConfig,
    selected: Vec<String>,
    cancellation: Arc<AtomicBool>,
    state: Arc<Mutex<Option<MediaIndexSnapshot>>>,
) -> anyhow::Result<()> {
    let roots = selected.iter().map(|id| (id.clone(), format!("/media/{id}")))
        .collect::<BTreeMap<_, _>>();
    let folders_json = serde_json::to_string(&roots)?;
    let folders = MediaFolders::parse(&folders_json)?;
    let cancelled = || cancellation.load(Ordering::Acquire);
    let report = |event: IndexProgress| {
        if let Err(error) = apply_progress(&state, event) {
            tracing::error!(%error, "cannot update media index progress");
        }
    };
    update_task(&state, |snapshot| snapshot.phase = "scanning".to_owned())?;
    let mut db = utils::connect_postgres(
        &postgres.host,
        Some(postgres.port),
        &postgres.username,
        &postgres.password,
        &postgres.database,
    ).context("connecting to PostgreSQL for media indexing failed")?;
    let paths = index::scan_and_sync(&mut db, &folders, &selected, &cancelled, &report)?;
    update_task(&state, |snapshot| {
        snapshot.paths_scanned = paths.paths_scanned;
        snapshot.paths_synced = paths.paths_synced;
        snapshot.paths_deleted = paths.paths_deleted;
        snapshot.phase = "hashing".to_owned();
        snapshot.completed = 0;
        snapshot.total = 0;
        snapshot.folder_id = None;
        snapshot.related_path = None;
    })?;
    let hashes = index::hash_and_sync(&mut db, &folders, &selected, &cancelled, &report)?;
    update_task(&state, |snapshot| {
        snapshot.hashes_succeeded = hashes.hashes_succeeded;
        snapshot.hashes_failed = hashes.hashes_failed;
        snapshot.failures = hashes.failures.into_iter().take(MAX_FAILURE_DETAILS).collect();
        snapshot.status = if snapshot.hashes_failed > 0 {
            "completed_with_errors".to_owned()
        } else {
            "completed".to_owned()
        };
        snapshot.finished_at = Some(unix_millis());
        snapshot.phase = "completed".to_owned();
        snapshot.folder_id = None;
        snapshot.related_path = None;
    })?;
    Ok(())
}

/// 将共享库事件合并至可查询的任务快照.
fn apply_progress(
    state: &Mutex<Option<MediaIndexSnapshot>>,
    event: IndexProgress,
) -> anyhow::Result<()> {
    let mut state = state.lock()
        .map_err(|_| anyhow::anyhow!("media index state lock poisoned"))?;
    let snapshot = state.as_mut().context("media index task snapshot is missing")?;
    let phase = phase_name(event.phase);
    if snapshot.phase != phase {
        snapshot.completed = 0;
        snapshot.total = 0;
    }
    snapshot.phase = phase.to_owned();
    if event.folder_id.is_some() {
        snapshot.folder_id = event.folder_id;
    }
    if event.related_path.is_some() {
        snapshot.related_path = event.related_path;
    }
    snapshot.completed = snapshot.completed.max(event.completed);
    snapshot.total = snapshot.total.max(event.total);
    snapshot.bytes_processed = snapshot.bytes_processed.max(event.bytes_processed);
    snapshot.paths_scanned = snapshot.paths_scanned.max(event.paths_scanned);
    snapshot.paths_synced = snapshot.paths_synced.max(event.paths_synced);
    snapshot.paths_deleted = snapshot.paths_deleted.max(event.paths_deleted);
    snapshot.hashes_succeeded = snapshot.hashes_succeeded.max(event.hashes_succeeded);
    if let Some(failure) = event.failure {
        snapshot.hashes_failed += 1;
        if snapshot.failures.len() < MAX_FAILURE_DETAILS {
            snapshot.failures.push(sanitize_failure(failure));
        }
    }
    Ok(())
}

/// 更新当前任务状态并显式处理锁错误.
fn update_task(
    state: &Mutex<Option<MediaIndexSnapshot>>,
    update: impl FnOnce(&mut MediaIndexSnapshot),
) -> anyhow::Result<()> {
    let mut state = state.lock()
        .map_err(|_| anyhow::anyhow!("media index state lock poisoned"))?;
    let snapshot = state.as_mut().context("media index task snapshot is missing")?;
    update(snapshot);
    Ok(())
}

/// 记录任务失败并移除可能泄露的媒体绝对路径.
fn finish_error(
    state: &Mutex<Option<MediaIndexSnapshot>>,
    task_id: &str,
    folder_ids: &[String],
    error: anyhow::Error,
) {
    let Ok(mut state) = state.lock() else {
        tracing::error!("cannot record media index task failure because state lock is poisoned");
        return;
    };
    let Some(snapshot) = state.as_mut().filter(|snapshot| snapshot.task_id == task_id) else {
        return;
    };
    if error.downcast_ref::<index::IndexCancelled>().is_some() {
        snapshot.status = "cancelled".to_owned();
        snapshot.phase = "cancelled".to_owned();
    } else {
        snapshot.status = "failed".to_owned();
        snapshot.phase = "failed".to_owned();
        let mut message = format!("{error:#}");
        for folder_id in folder_ids {
            message = message.replace(
                &format!("/media/{folder_id}"),
                &format!("folder {folder_id}"),
            );
        }
        snapshot.failures.push(IndexFailure {
            folder_id: String::new(),
            related_path: String::new(),
            message: limit_failure_message(message),
        });
        snapshot.failures.truncate(MAX_FAILURE_DETAILS);
    }
    snapshot.finished_at = Some(unix_millis());
}

/// 限制单个媒体失败摘要的长度并保留逻辑地址字段.
fn sanitize_failure(mut failure: IndexFailure) -> IndexFailure {
    failure.message = limit_failure_message(failure.message);
    failure
}

/// 按字符数限制失败文本并避免截断 UTF-8 字符.
fn limit_failure_message(message: String) -> String {
    message.chars().take(MAX_FAILURE_LENGTH).collect()
}

/// 为任务状态使用稳定的 API 阶段名称.
fn phase_name(phase: IndexPhase) -> &'static str {
    match phase {
        IndexPhase::Scanning => "scanning",
        IndexPhase::SyncingPaths => "syncing_paths",
        IndexPhase::Hashing => "hashing",
        IndexPhase::WritingHashes => "writing_hashes",
    }
}

/// 判断状态是否仍占用唯一后台任务名额.
fn is_active(status: &str) -> bool {
    matches!(status, "running" | "cancelling")
}

/// 生成任务标识并避免系统时间回拨导致标识重复.
fn next_task_id() -> String {
    let timestamp = unix_millis();
    format!("media-index-{timestamp}-{}", NEXT_TASK_ID.fetch_add(1, Ordering::Relaxed))
}

/// 返回当前 Unix 时间的毫秒数并钳制到 API 数值范围.
fn unix_millis() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_millis().min(u64::MAX as u128) as u64)
}
