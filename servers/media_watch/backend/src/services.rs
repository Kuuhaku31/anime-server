
// servers/media_watch/backend/src/services.rs
// 按依赖顺序初始化和读取进程级唯一 Manager.

use std::{path::PathBuf, sync::OnceLock};

use anyhow::{anyhow, Result};

use crate::{
    cache::CacheManager, config::AppConfigManager, constants,
    db::DatabaseManager, media_index::MediaIndexManager, process::ProcessManager,
};

/// 全局应用配置实例.
static CONFIG: OnceLock<AppConfigManager> = OnceLock::new();
/// 全局数据库实例.
static DATABASE: OnceLock<DatabaseManager> = OnceLock::new();
/// 全局缓存实例.
static CACHE: OnceLock<CacheManager> = OnceLock::new();
/// 全局进程预算实例.
static PROCESS: OnceLock<ProcessManager> = OnceLock::new();
/// 全局媒体索引任务管理器.
static MEDIA_INDEX: OnceLock<MediaIndexManager> = OnceLock::new();

/// 从环境配置依赖并初始化服务管理器, 不读取或修改数据库 schema.
pub(crate) async fn initialize() -> Result<()> {
    let config = register(&CONFIG, AppConfigManager::load()?, "config")?;
    crate::utils::check_tools().await?;
    let database = DatabaseManager::initialize(
        &config.postgres,
        config.folder_ids.clone(),
        PathBuf::from(constants::VIDEO_ROOT),
    ).await?;
    register(&DATABASE, database, "database")?;
    register(
        &MEDIA_INDEX,
        MediaIndexManager::new(config.postgres.clone(), config.folder_ids.clone()),
        "media index",
    )?;
    let processes = register(&PROCESS, ProcessManager::new(config.max_processes, config.max_total_ffmpeg_threads), "process")?;
    register(&CACHE, CacheManager::new(constants::CACHE_DIR.into(), processes).await?, "cache")?;
    Ok(())
}

/// 返回唯一应用配置实例.
pub(crate) fn config() -> &'static AppConfigManager {
    CONFIG.get().expect("application config is not initialized")
}

/// 返回唯一数据库实例.
pub(crate) fn database() -> &'static DatabaseManager {
    DATABASE.get().expect("database manager is not initialized")
}

/// 返回唯一缓存实例.
pub(crate) fn cache() -> &'static CacheManager {
    CACHE.get().expect("cache manager is not initialized")
}

/// 返回唯一进程预算实例.
pub(crate) fn process() -> &'static ProcessManager {
    PROCESS.get().expect("process manager is not initialized")
}

/// 返回唯一媒体索引任务管理器.
pub(crate) fn media_index() -> &'static MediaIndexManager {
    MEDIA_INDEX.get().expect("media index manager is not initialized")
}

/// 注册只读单例, 拒绝覆盖任何已经存在的实例.
fn register<T>(slot: &'static OnceLock<T>, value: T, name: &str) -> Result<&'static T> {
    slot.set(value).map_err(|_| anyhow!("{name} manager is already initialized"))?;
    Ok(slot.get().expect("registered manager must exist"))
}
