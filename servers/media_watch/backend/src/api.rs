
// servers/media_watch/backend/src/api.rs
// 聚合 PostgreSQL 播放服务并公开 HTTP API 契约.

use std::path::{Path as FilePath, PathBuf};

use axum::{
    body::Body, extract::{rejection::JsonRejection, Path, Request},
    http::{header, HeaderValue, StatusCode}, response::{IntoResponse, Response},
    routing::{delete, get, post, put}, Json, Router,
};
use anime_tool::danmaku::DanmakuComment;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tower_http::services::ServeFile;

use crate::{
    cache::CacheSnapshot, config::DanmakuSettings, constants::CACHE_VERSION, db::DatabaseManager, models::{
        CacheSpec,
        MediaConfigs,
        MediaMetadata,
        PlaybackQuery,
    }, process::{self, ProcessManager}, services,
};


/// 按路径完整替换媒体播放配置的请求.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SaveMediaConfigsRequest {
    /// 容器内媒体路径.
    pub(crate) path: PathBuf,
    /// 要完整保存的播放位置和流选择.
    pub(crate) configs: MediaConfigs,
}

// 各项 JSON 响应类型
type GetConfigResponse = Json<ConfigResponseBody>;
type ListMediaResponse = Json<Vec<ListMediaResponseItem>>;
type MediaMetadataResponse = Json<MediaMetadataResponseBody>;
type SaveMediaConfigsResponse = StatusCode;
type LoadDanmakuResponse = Json<Vec<DanmakuComment>>;
type BuildCacheResponse = Json<BuildCacheResponseBody>;
type ListCacheResponse = Json<CacheListResponseBody>;
type CacheDetailResponse = Json<CacheSnapshot>;
type DeleteCacheResponse = StatusCode;
type PlaybackAssetResponse = Response;

/// 描述前端初始化所需的公开配置.
#[derive(Debug, Serialize)]
struct ConfigResponseBody {
    /// 网页是否默认启用深色模式.
    default_dark_mode: bool,
    /// 服务端当前保存的画面弹幕设置.
    danmaku: DanmakuSettings,
}

/// 描述媒体列表中数据库登记的单个路径及共享配置.
#[derive(Debug, Serialize)]
struct ListMediaResponseItem {
    /// 内容记录 ID, 对应数据库 media_id.
    file_id: String,
    /// 容器内媒体路径.
    path: PathBuf,
    /// 数据库登记的媒体大小字节数.
    file_size: i64,
    /// 同内容路径共享的播放配置.
    configs: MediaConfigs,
    /// 同内容路径共享的 DandanPlay 剧集 ID, null 表示尚未关联.
    episode_id: Option<i64>,
    /// 已关联动画的季度标题.
    anime_title: Option<String>,
    /// 已关联的剧集号.
    episode_number: Option<String>,
    /// 已关联的剧集标题.
    episode_title: Option<String>,
}

/// 描述手动设置或清除剧集关联的请求.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct EpisodeIdRequest {
    /// 正数剧集 ID, null 表示清除关联.
    #[serde(deserialize_with = "deserialize_episode_id")]
    episode_id: Option<i64>,
}

/// 区分显式 null 和缺少剧集 ID 字段的请求.
fn deserialize_episode_id<'de, D>(deserializer: D) -> Result<Option<i64>, D::Error>
where D: serde::Deserializer<'de> {
    Option::<i64>::deserialize(deserializer)
}

/// 描述一次 Dandanplay 精确识别的结果.
#[derive(Debug, Serialize)]
struct IdentifyResponse {
    /// 匹配到的剧集 ID, null 表示没有精确匹配.
    episode_id: Option<i64>,
}

/// 描述通过媒体关联剧集刷新完整动画包后的入库结果.
#[derive(Debug, Serialize)]
struct RefreshAnimeResponse {
    /// 本次同步的 Dandanplay 动画 ID.
    anime_id: i64,
    /// 本次插入或更新的剧集数量.
    episode_count: usize,
}

/// 描述需要识别的授权媒体路径.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct IdentifyRequest {
    /// 本次识别使用的媒体副本路径.
    path: PathBuf,
}

/// 描述单个媒体实时探测得到的 metadata 和共享配置.
#[derive(Debug, Serialize)]
struct MediaMetadataResponseBody {
    /// 本次探测得到的媒体元数据.
    metadata: MediaMetadata,
    /// 探测时读取的共享播放配置.
    configs: MediaConfigs,
}

/// 描述缓存构建结果及媒体探测信息.
#[derive(Debug, Serialize)]
struct BuildCacheResponseBody {
    /// 新建或复用的缓存条目.
    cache: CacheSnapshot,
    /// 当前路径重新探测得到的媒体元数据.
    media_meta: MediaMetadata,
    /// 后端读取的共享播放配置.
    media_configs: MediaConfigs,
}

/// 描述全部缓存条目的列表响应.
#[derive(Debug, Serialize)]
struct CacheListResponseBody {
    /// 按 handle_id 排序的缓存条目.
    entries: Vec<CacheSnapshot>,
}


/// 组装业务路由, 不向 Axum 注入业务 AppState.
pub(crate) fn router() -> Router {
    Router::new()
    .route("/api/config", get(get_config))

    .route("/api/media", get(list_media))
    .route("/api/media/index-task", get(get_media_index_task).post(start_media_index_task))
    .route("/api/media/index-task/{task_id}", delete(cancel_media_index_task))
    .route("/api/media/{file_id}/metadata", get(media_metadata))
    .route("/api/media/{file_id}/episode", put(set_media_episode))
    .route("/api/media/{file_id}/identify", post(identify_media))
    .route("/api/media/{file_id}/anime/refresh", post(refresh_media_anime))
    .route("/api/media/configs", put(save_media_configs))

    .route("/api/danmaku/{episode_id}", get(load_danmaku))
    .route("/api/danmaku/{episode_id}/refresh", post(refresh_danmaku))

    .route("/api/cache", get(list_cache).post(build_cache))
    .route("/api/cache/{handle_id}", get(cache_detail).delete(delete_cache))
    .route("/api/cache/{handle_id}/retry", post(retry_cache))
    .route("/api/cache/{handle_id}/pause", post(pause_cache))
    .route("/api/cache/{handle_id}/priority", post(prioritize_cache))
    .route("/playback/{handle_id}/{asset_name}", get(playback_asset))
}

/// 提供前端初始化所需的主题和弹幕默认设置.
async fn get_config() -> GetConfigResponse {
    Json(ConfigResponseBody {
        default_dark_mode: true,
        danmaku: services::config().danmaku.clone(),
    })
}

/// 返回当前或最近媒体索引任务快照.
async fn get_media_index_task() -> Result<Response, ApiError> {
    match services::media_index().snapshot().map_err(ApiError::internal)? {
        Some(snapshot) => Ok(Json(snapshot).into_response()),
        None => Ok(StatusCode::NO_CONTENT.into_response()),
    }
}

/// 提交唯一挂载目录的后台索引任务.
async fn start_media_index_task() -> Result<Response, ApiError> {
    match services::media_index().start()
        .await.map_err(ApiError::internal)?
    {
        crate::media_index::StartResult::Started(snapshot) => {
            Ok((StatusCode::ACCEPTED, Json(snapshot)).into_response())
        }
        crate::media_index::StartResult::Existing(snapshot) => {
            Ok((StatusCode::CONFLICT, Json(snapshot)).into_response())
        }
    }
}

/// 请求取消指定任务并返回其最新状态.
async fn cancel_media_index_task(
    Path(task_id): Path<String>,
) -> Result<Json<crate::media_index::MediaIndexSnapshot>, ApiError> {
    services::media_index().cancel(&task_id)
        .map_err(ApiError::internal)?
        .map(Json)
        .ok_or_else(|| ApiError::missing("media index task not found"))
}

/// 读取当前 folder 已索引路径, 播放配置和剧集关联.
async fn list_media()
-> Result<ListMediaResponse, ApiError>
{
    let records = services::database().list_paths_with_configs().await.map_err(ApiError::internal)?;
    Ok(records.into_iter().map(|record|
        ListMediaResponseItem {
            file_id: record.file_id,
            path: record.path,
            file_size: record.file_size,
            configs: record.configs,
            episode_id: record.episode_id,
            anime_title: record.anime_title,
            episode_number: record.episode_number,
            episode_title: record.episode_title,
        }).collect::<Vec<_>>().into())
}

/// 手动设置或清除授权媒体的 Dandanplay 剧集关联.
async fn set_media_episode(
    Path(file_id): Path<String>,
    input: Result<Json<EpisodeIdRequest>, JsonRejection>,
) -> Result<StatusCode, ApiError> {
    if !crate::utils::check_sha256_ok(&file_id) {
        return Err(ApiError::bad("file_id must be a SHA-256 hex string"));
    }
    let Json(request) = input.map_err(ApiError::bad)?;
    if request.episode_id.is_some_and(|id| id <= 0 || id > 9_007_199_254_740_991) {
        return Err(ApiError::bad("episode_id must be a positive safe integer or null"));
    }
    let updated = services::database().set_episode_id(&file_id, request.episode_id, None, None)
        .await.map_err(episode_update_error)?;
    if !updated { return Err(ApiError::missing("media file not found")); }
    Ok(StatusCode::NO_CONTENT)
}

/// 使用已索引的文件名, 前缀 MD5 和大小请求 Dandanplay 精确识别.
async fn identify_media(
    Path(file_id): Path<String>,
    input: Result<Json<IdentifyRequest>, JsonRejection>,
) -> Result<Json<IdentifyResponse>, ApiError> {
    if !crate::utils::check_sha256_ok(&file_id) {
        return Err(ApiError::bad("file_id must be a SHA-256 hex string"));
    }
    let Json(request) = input.map_err(ApiError::bad)?;
    let source = services::database().identification_source(&file_id, &request.path).await.map_err(|error| {
        match error {
            sqlx::Error::RowNotFound => ApiError::missing("media file not found"),
            sqlx::Error::Protocol(message) => ApiError::bad(message),
            error => ApiError::internal(error),
        }
    })?;
    if source.prefix_md5.as_ref().is_none_or(|md5| md5.len() != 16) || source.file_size <= 0 {
        return Err(ApiError::media("media index is missing a valid prefix MD5 or file size"));
    }
    let expected_episode = source.episode_id;
    let result = tokio::task::spawn_blocking(move || identify_with_ddp(source)).await
        .map_err(|error| ApiError::internal(format!("identification worker failed: {error}")))?
        .map_err(|error| {
            tracing::warn!(error = %error, "Dandanplay identification failed");
            ApiError::media("Dandanplay identification failed; check server configuration and logs")
        })?;
    if let Some(episode_id) = result {
        if episode_id > 9_007_199_254_740_991 {
            return Err(ApiError::media("Dandanplay returned an unsupported episode ID"));
        }
        let changed = services::database()
            .set_episode_id(&file_id, Some(episode_id), Some(expected_episode), Some(&request.path))
            .await.map_err(episode_update_error)?;
        if !changed {
            return Err(ApiError { status: StatusCode::CONFLICT,
                message: "media association changed or is no longer available".to_owned() });
        }
    }
    Ok(Json(IdentifyResponse { episode_id: result }))
}

/// 使用授权媒体当前关联的剧集 ID 获取并事务同步完整动画包.
async fn refresh_media_anime(
    Path(file_id): Path<String>,
) -> Result<Json<RefreshAnimeResponse>, ApiError> {
    if !crate::utils::check_sha256_ok(&file_id) {
        return Err(ApiError::bad("file_id must be a SHA-256 hex string"));
    }
    let episode_id = services::database().episode_id(&file_id).await.map_err(|error| {
        match error {
            sqlx::Error::RowNotFound => ApiError::missing("media file not found"),
            error => ApiError::internal(error),
        }
    })?.filter(|id| *id > 0 && *id <= 9_007_199_254_740_991)
        .ok_or_else(|| ApiError::media("media has no valid episode association; save an episode ID first"))?;
    let config = services::config().postgres.clone();
    let (anime_id, episode_count) = tokio::task::spawn_blocking(move || -> anyhow::Result<_> {
        let client = ddp_client()?;
        let mut db = anime_tool::kg::utils::connect_postgres(
            &config.host, Some(config.port), &config.username, &config.password, &config.database,
        )?;
        anime_tool::kg::ddp_package::sync_episode_package(&client, &mut db, episode_id)
    }).await.map_err(ApiError::internal)?.map_err(|error| {
        tracing::warn!(episode_id, error = %error, "Dandanplay anime package synchronization failed");
        ApiError::media("Dandanplay anime package synchronization failed; check server configuration and logs")
    })?;
    Ok(Json(RefreshAnimeResponse { anime_id, episode_count }))
}

/// 将缺少剧集元数据的外键错误转换为可操作的提示.
fn episode_update_error(error: sqlx::Error) -> ApiError {
    if error.as_database_error().is_some_and(|error| error.is_foreign_key_violation()) {
        ApiError::media("episode is not in the local database; synchronize Dandanplay metadata first")
    } else {
        ApiError::internal(error)
    }
}

/// 在线程池中调用共享 Dandanplay 客户端并解析唯一精确匹配.
fn identify_with_ddp(source: crate::db::IdentificationSource) -> anyhow::Result<Option<i64>> {
    use anyhow::Context;
    let client = ddp_client()?;
    let md5 = source.prefix_md5.context("media prefix MD5 is missing")?;
    let response = client.match_hash_only(&source.file_name, &md5, source.file_size)?;
    anime_tool::kg::utils::parse_ddp_exact_match(&response)
}

/// 从共享环境配置创建在线识别和弹幕同步使用的签名客户端.
fn ddp_client() -> anyhow::Result<anime_tool::dandanplay::DdpApiClient> {
    use anyhow::{ensure, Context};
    let appid = std::env::var("ANIME_TOOL_APPID").context("ANIME_TOOL_APPID is required")?;
    let secret = std::env::var("ANIME_TOOL_APPSECRET").context("ANIME_TOOL_APPSECRET is required")?;
    ensure!(!appid.trim().is_empty() && !secret.trim().is_empty(), "Dandanplay credentials cannot be empty");
    let base = match std::env::var("DANDANPLAY_API_BASE") {
        Ok(value) => value,
        Err(std::env::VarError::NotPresent) => "https://api.dandanplay.net".to_owned(),
        Err(error) => return Err(error.into()),
    };
    let timeout = match std::env::var("REQUEST_TIMEOUT") {
        Ok(value) => value.parse::<u64>().context("REQUEST_TIMEOUT must be a positive integer")?,
        Err(std::env::VarError::NotPresent) => 15,
        Err(error) => return Err(error.into()),
    };
    ensure!(timeout > 0, "REQUEST_TIMEOUT must be positive");
    anime_tool::dandanplay::DdpApiClient::new(
        appid, secret, std::time::Duration::from_secs(timeout), &base, std::time::Duration::ZERO,
    )
}

/// 按数据库内容 ID 探测一个仍存在的媒体副本.
async fn media_metadata(Path(file_id): Path<String>) -> Result<MediaMetadataResponse, ApiError> {
    if !crate::utils::check_sha256_ok(&file_id) {
        return Err(ApiError::bad("file_id must be a SHA-256 hex string"));
    }
    let database = services::database();
    let sources = database.paths_with_configs_by_id(&file_id).await.map_err(ApiError::internal)?;
    if sources.is_empty() { return Err(ApiError::missing("media file not found")); }

    for source in sources {
        match database.resolve_source_file(&source).await {
            Ok(resolved) => {
                let metadata = services::process().probe(&resolved).await.map_err(ApiError::media)?;
                return Ok(Json(MediaMetadataResponseBody { metadata, configs: source.configs }));
            }
            Err(error) if error.downcast_ref::<std::io::Error>()
                .is_some_and(|error| error.kind() == std::io::ErrorKind::NotFound) => {}
            Err(error) => return Err(ApiError::media(format!("{error:#}"))),
        }
    }
    Err(ApiError::missing("media file is unavailable"))
}


/// 校验配置后保存
async fn save_media_configs(input: Result<Json<SaveMediaConfigsRequest>, JsonRejection>)
-> Result<SaveMediaConfigsResponse, ApiError>
{
    let Json(SaveMediaConfigsRequest { path, configs }) = input.map_err(ApiError::bad)?;
    if configs.position.is_some_and(|position| !position.is_finite() || position < 0.0) {
        return Err(ApiError::bad("position must be finite and non-negative"));
    }
    if [configs.video_stream_index, configs.audio_stream_index, configs.subtitle_stream_index]
        .into_iter().flatten().any(|index| index < 0) {
        return Err(ApiError::bad("stream indices must be non-negative"));
    }
    services::database().save_configs_by_path(&path, &configs).await.map_err(|error| {
        if matches!(error, sqlx::Error::RowNotFound) { ApiError::missing(error) }
        else { ApiError::internal(error) }
    })?;
    Ok(StatusCode::NO_CONTENT)
}

/// 从共享 PostgreSQL 表读取正整数剧集 ID 对应的弹幕.
async fn load_danmaku(Path(episode_id): Path<i64>) -> Result<LoadDanmakuResponse, ApiError> {
    if episode_id <= 0 {
        return Err(ApiError::bad("episode_id must be a positive integer"));
    }
    load_danmaku_from_database(episode_id).await.map(Json)
}

/// 在线程池中通过共享库读取并校验数据库弹幕.
async fn load_danmaku_from_database(episode_id: i64) -> Result<Vec<DanmakuComment>, ApiError> {
    let episode_id = u64::try_from(episode_id)
        .map_err(|_| ApiError::bad("episode_id must be a positive integer"))?;
    let config = services::config().postgres.clone();
    tokio::task::spawn_blocking(move || -> anyhow::Result<Vec<DanmakuComment>> {
        let mut db = anime_tool::kg::utils::connect_postgres(
            &config.host,
            Some(config.port),
            &config.username,
            &config.password,
            &config.database,
        )?;
        anime_tool::danmaku::load_danmaku(&mut db, episode_id)
    })
    .await
    .map_err(ApiError::internal)?
    .map_err(ApiError::internal)
}

/// 获取已授权剧集的完整弹幕, 事务写入后重新查询数据库返回.
async fn refresh_danmaku(Path(episode_id): Path<i64>) -> Result<LoadDanmakuResponse, ApiError> {
    if episode_id <= 0 || episode_id > 9_007_199_254_740_991 {
        return Err(ApiError::bad("episode_id must be a positive safe integer"));
    }
    if !services::database().has_episode(episode_id).await.map_err(ApiError::internal)? {
        return Err(ApiError::missing("episode is not associated with an authorized media file"));
    }
    let sync_episode_id = u64::try_from(episode_id)
        .map_err(|_| ApiError::bad("episode_id must be a positive safe integer"))?;
    let config = services::config().postgres.clone();
    tokio::task::spawn_blocking(move || -> anyhow::Result<()> {
        let client = ddp_client()?;
        let mut db = anime_tool::kg::utils::connect_postgres(
            &config.host, Some(config.port), &config.username, &config.password, &config.database,
        )?;
        anime_tool::kg::ddp_danmaku::sync_episode(&client, &mut db, sync_episode_id)?;
        Ok(())
    }).await.map_err(ApiError::internal)?.map_err(|error| {
        tracing::warn!(error = %error, "Dandanplay danmaku synchronization failed");
        ApiError::media("Dandanplay danmaku synchronization failed; check server configuration and logs")
    })?;
    load_danmaku_from_database(episode_id).await.map(Json)
}


/// 接受 PlaybackQuery 并启动或复用转码, 不创建播放映射或等待编码完成.
async fn build_cache(input: Result<Json<PlaybackQuery>, JsonRejection>)
-> Result<BuildCacheResponse, ApiError>
{
    let Json(query) = input.map_err(ApiError::bad)?;
    let (media_id, media, media_configs) = prepare_media(
        &query.path, services::database(), services::process(),
    ).await?;

    // 构建实际缓存配置
    let spec = {
        let query: &PlaybackQuery = &query;
        let metadata: &MediaMetadata = &media;
        let configs: &MediaConfigs = &media_configs;
        let video_stream_index = query.video_stream_index.or(configs.video_stream_index)
            .or_else(|| metadata.video_streams.first().map(|stream| stream.stream_index))
            .ok_or_else(|| ApiError::media("media has no playable video stream"))?;
        let audio_stream_index = query.audio_stream_index.unwrap_or_else(|| configs.audio_stream_index.or_else(||
            metadata.audio_streams.iter().find(|stream| stream.is_default)
                .or(metadata.audio_streams.first()).map(|stream| stream.stream_index)));
        let subtitle_stream_index = query.subtitle_stream_index.unwrap_or_else(|| configs.subtitle_stream_index.or_else(||
            metadata.subtitle_streams.iter().find(|stream| stream.is_default || stream.is_forced)
                .map(|stream| stream.stream_index)));
        Ok(CacheSpec::new(media_id, video_stream_index, audio_stream_index, subtitle_stream_index, CACHE_VERSION.to_string()))
    }?;
    let mut snapshot = services::cache().build(spec, query.path, media.clone(),
        services::config(), services::process()).await.map_err(ApiError::cache)?;
    snapshot.source_path = source_path(&snapshot.spec.media_id, services::database()).await?;
    Ok(Json(BuildCacheResponseBody { cache: snapshot, media_meta: media, media_configs }))
}

/// 获取全部缓存及转码 worker 占用合计, 不探测媒体或启动任务.
async fn list_cache()
-> Result<ListCacheResponse, ApiError>
{
    let snapshots = services::cache().list().await.map_err(ApiError::cache)?;
    let file_ids = snapshots.iter().map(|snapshot| snapshot.spec.media_id.clone())
        .collect::<std::collections::HashSet<_>>().into_iter().collect::<Vec<_>>();
    let database = services::database();
    let sources = database.sources_by_ids(&file_ids).await.map_err(ApiError::internal)?;
    let mut source_paths: std::collections::HashMap<String, Option<PathBuf>> =
        file_ids.into_iter().map(|file_id| (file_id, None)).collect();
    for source in sources {
        if source_paths.get(&source.file_id).is_some_and(Option::is_some) {
            continue;
        }
        match database.resolve_source_file(&source).await {
            Ok(path) => {
                source_paths.insert(source.file_id, Some(path));
            }
            Err(error) if error.downcast_ref::<std::io::Error>()
                .is_some_and(|error| error.kind() == std::io::ErrorKind::NotFound) => {}
            Err(error) => return Err(ApiError::media(format!("{error:#}"))),
        }
    }
    let mut entries = Vec::with_capacity(snapshots.len());
    for mut snapshot in snapshots {
        snapshot.source_path = source_paths.get(&snapshot.spec.media_id).cloned().flatten();
        entries.push(snapshot);
    }
    Ok(Json(CacheListResponseBody { entries }))
}

/// 查询单个句柄状态
async fn cache_detail(Path(handle_id): Path<String>)
-> Result<CacheDetailResponse, ApiError>
{
    let mut snapshot = services::cache().status(&handle_id).await.map_err(ApiError::cache)?;
    snapshot.source_path = source_path(&snapshot.spec.media_id, services::database()).await?;
    Ok(Json(snapshot))
}

/// 重新校验源文件身份和全部实际流
async fn retry_cache(Path(handle_id): Path<String>)
-> Result<BuildCacheResponse, ApiError>
{
    // 获取缓存实例的规格信息
    let spec = services::cache().spec(&handle_id).await.map_err(ApiError::cache)?;

    // 找到一个源文件路径
    let source = source_path(&spec.media_id, services::database()).await?
    .ok_or_else(|| ApiError::missing("cache source media is unavailable"))?;

    // 准备媒体信息和配置
    let (_, media, media_configs) = prepare_media(
        &source, services::database(), services::process(),
    ).await?;

    let mut snapshot = services::cache().retry(&handle_id, source, media.clone(),
    services::config(), services::process()).await.map_err(ApiError::cache)?;
    snapshot.source_path = source_path(&snapshot.spec.media_id, services::database()).await?;

    Ok(Json(BuildCacheResponseBody { cache: snapshot, media_meta: media, media_configs }))
}

/// 为已授权缓存设置播放优先级, 仅显式恢复尚未运行的未完成缓存.
async fn prioritize_cache(Path(handle_id): Path<String>) -> Result<CacheDetailResponse, ApiError> {
    let mut snapshot = services::cache().status(&handle_id).await.map_err(ApiError::cache)?;
    let source = source_path(&snapshot.spec.media_id, services::database()).await?
        .ok_or_else(|| ApiError::missing("cache source media is unavailable"))?;
    services::process().prioritize(&handle_id);
    if matches!(snapshot.phase.as_str(), "ready" | "loading") {
        let (_, media, _) = prepare_media(&source, services::database(), services::process()).await?;
        snapshot = services::cache().retry(&handle_id, source.clone(), media,
            services::config(), services::process()).await.map_err(ApiError::cache)?;
    }
    snapshot.source_path = Some(source);
    Ok(Json(snapshot))
}

/// 暂停缓存生成并等待任务回收, 请求断开也不遗留停止中的句柄.
async fn pause_cache(Path(handle_id): Path<String>) -> Result<CacheDetailResponse, ApiError> {
    let mut snapshot = tokio::spawn(async move { services::cache().pause(&handle_id).await })
        .await.map_err(ApiError::internal)?.map_err(ApiError::cache)?;
    snapshot.source_path = source_path(&snapshot.spec.media_id, services::database()).await?;
    Ok(Json(snapshot))
}

/// 删除缓存实例
async fn delete_cache(Path(handle_id): Path<String>) -> Result<DeleteCacheResponse, ApiError> {
    tokio::spawn(async move { services::cache().remove(&handle_id).await })
    .await.map_err(ApiError::internal)?.map_err(ApiError::cache)?;
    Ok(StatusCode::NO_CONTENT)
}

/// 获取播放资源
async fn
playback_asset(Path((handle_id, asset_name)): Path<(String, String)>, request: Request)
-> Result<PlaybackAssetResponse, ApiError>
{
    if !process::media_filename(&asset_name) { return Err(ApiError::missing("playback asset not found")); }
    let spec = services::cache().spec(&handle_id).await.map_err(ApiError::cache)?;
    if source_path(&spec.media_id, services::database()).await?.is_none() {
        return Err(ApiError::missing("cache source media is unavailable"));
    }
    let path = services::cache().media_path(&handle_id, &asset_name).await.map_err(ApiError::missing)?;
    let mut response = ServeFile::new(path).try_call(request).await.map_err(ApiError::internal)?.map(Body::new);
    if response.status().is_success() {
        let mime = if asset_name.ends_with(".m3u8") { "application/vnd.apple.mpegurl" }
            else if asset_name.ends_with(".m4s") { "video/iso.segment" } else { "video/mp4" };
        response.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static(mime));
    }
    response.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response.headers_mut().insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    Ok(response)
}

// ========================================================================== //

/// 按稳定顺序选择第一个存在且通过索引大小校验的媒体副本.
async fn source_path(media_id: &str, database: &DatabaseManager) -> Result<Option<PathBuf>, ApiError> {
    let sources = database.paths_with_configs_by_id(media_id).await.map_err(ApiError::internal)?;
    for source in sources {
        match database.resolve_source_file(&source).await {
            Ok(path) => return Ok(Some(path)),
            Err(error) if error.downcast_ref::<std::io::Error>()
                .is_some_and(|error| error.kind() == std::io::ErrorKind::NotFound) => {},
            Err(error) => return Err(ApiError::media(format!("{error:#}"))),
        }
    }
    Ok(None)
}

/// 按数据库路径读取已登记身份, 校验文件后探测媒体信息.
async fn prepare_media(
    path: &FilePath,
    database: &DatabaseManager,
    processes: &ProcessManager,
) -> Result<(String, MediaMetadata, MediaConfigs), ApiError>
{
    let source = database.source_by_path(path).await.map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::missing("media path is not indexed"))?;
    let resolved = database.resolve_source_file(&source).await.map_err(ApiError::media)?;
    let metadata = processes.probe(&resolved).await.map_err(ApiError::media)?;
    Ok((source.file_id, metadata, source.configs))
}


/// 保存业务错误状态和可记录的诊断文本.
#[derive(Debug)]
struct ApiError {
    /// HTTP 响应状态.
    status: StatusCode,
    /// 返回并记录的错误说明.
    message: String,
}

impl ApiError {
    /// 表示客户端请求格式或选择不合法.
    fn bad(error: impl std::fmt::Display) -> Self {
        Self { status: StatusCode::BAD_REQUEST, message: error.to_string() }
    }

    /// 表示源媒体无法探测或读取.
    fn media(error: impl std::fmt::Display) -> Self {
        Self { status: StatusCode::UNPROCESSABLE_ENTITY, message: error.to_string() }
    }

    /// 表示内部 I/O 或管理器操作失败.
    fn internal(error: impl std::fmt::Display) -> Self {
        Self { status: StatusCode::INTERNAL_SERVER_ERROR, message: error.to_string() }
    }

    /// 表示媒体, 缓存句柄或资源不存在.
    fn missing(error: impl std::fmt::Display) -> Self {
        Self { status: StatusCode::NOT_FOUND, message: error.to_string() }
    }

    /// 缓存操作保留缺失和停止冲突语义, 其他错误明确报告为内部失败.
    fn cache(error: anyhow::Error) -> Self {
        match error.downcast_ref::<crate::cache::CacheError>() {
            Some(crate::cache::CacheError::NotFound) => Self::missing(error),
            Some(crate::cache::CacheError::Stopping | crate::cache::CacheError::Loading) =>
                Self { status: StatusCode::CONFLICT, message: error.to_string() },
            None => Self::internal(format!("{error:#}")),
        }
    }
}

impl IntoResponse for ApiError {
    /// 统一记录并序列化 API 错误, 不提供成功形状的默认数据.
    fn into_response(self) -> Response {
        tracing::warn!(status = self.status.as_u16(), error = self.message, "API request failed");
        (self.status, Json(json!({"error": self.message}))).into_response()
    }
}


#[cfg(test)]
#[path = "../tests/api/playback.rs"]
mod tests;
