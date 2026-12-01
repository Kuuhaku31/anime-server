
// servers/media_watch/backend/src/db.rs
// 只读共享 PostgreSQL 媒体索引并保存观看配置和查询弹幕.

use std::path::{Path, PathBuf};

use anyhow::{ensure, Context, Result};
use sqlx::{postgres::{PgConnectOptions, PgPoolOptions, PgSslMode}, PgPool, Row};

use crate::{
    config::PostgresConfig,
    models::{DanmakuComment, MediaConfigs},
};

/// 返回媒体列表中的内容身份, 容器路径, 文件大小, 观看配置和 episode ID.
pub(crate) type MediaPathList = Vec<MediaPathRecord>;

/// 描述已完成 PostgreSQL 索引的一条媒体路径.
#[derive(Debug, Clone)]
pub(crate) struct MediaPathRecord {
    /// 完整 SHA-256 的 64 位小写十六进制内容身份.
    pub(crate) file_id: String,
    /// 容器内媒体绝对路径.
    pub(crate) path: PathBuf,
    /// 逻辑路径登记的文件大小.
    pub(crate) file_size: i64,
    /// 按 SHA-256 共享的播放位置和流选择.
    pub(crate) configs: MediaConfigs,
    /// 大于 0 的 DandanPlay episode ID, NULL 和 -1 映射为 None.
    pub(crate) episode_id: Option<i64>,
}

/// 描述缓存和 metadata 查询使用的媒体路径及数据库大小.
#[derive(Debug, Clone)]
pub(crate) struct MediaSourceRecord {
    /// 完整 SHA-256 的 64 位小写十六进制内容身份.
    pub(crate) file_id: String,
    /// 容器内媒体绝对路径.
    pub(crate) path: PathBuf,
    /// path 表登记的文件大小.
    pub(crate) path_size: i64,
    /// media_file 表登记的文件大小.
    pub(crate) media_size: i64,
    /// 按内容共享的播放位置和流选择.
    pub(crate) configs: MediaConfigs,
}

/// 保存 PostgreSQL 连接池, 授权的逻辑文件夹和容器媒体根目录.
pub(crate) struct DatabaseManager {
    /// 当前服务唯一 PostgreSQL 连接池.
    pool: PgPool,
    /// 当前服务允许访问的逻辑文件夹标识.
    folder_ids: Vec<String>,
    /// 当前容器媒体根目录, 通常为 `/media`.
    media_root: PathBuf,
}

impl DatabaseManager {
    /// 建立 PostgreSQL 连接并只读验证运行所需的共享表结构.
    pub(crate) async fn initialize(
        config: &PostgresConfig,
        folder_ids: Vec<String>,
        media_root: PathBuf,
    ) -> Result<Self> {
        let options = PgConnectOptions::new()
            .host(&config.host)
            .port(config.port)
            .username(&config.username)
            .password(&config.password)
            .database(&config.database)
            .ssl_mode(PgSslMode::Prefer);
        let pool = PgPoolOptions::new()
            .max_connections(8)
            .connect_with(options)
            .await
            .context("cannot connect to PostgreSQL")?;
        let manager = Self { pool, folder_ids, media_root };
        manager.validate_schema().await?;
        Ok(manager)
    }

    /// 关闭连接池并等待正在使用的连接归还.
    pub(crate) async fn shutdown(&self) {
        self.pool.close().await;
    }

    /// 只通过 SELECT 验证媒体索引和弹幕表字段, 不管理共享 schema.
    async fn validate_schema(&self) -> Result<()> {
        sqlx::query(
            "SELECT p.folder_id, p.related_path, p.file_size, pf.file_sha256, \
             mf.file_size, mf.ddp_epi_id, mf.watch_position, mf.video_stream_index, \
             mf.audio_stream_index, mf.subtitle_stream_index \
             FROM public.path AS p \
             JOIN public.path_file AS pf \
               ON pf.folder_id = p.folder_id AND pf.related_path = p.related_path \
             JOIN public.media_file AS mf ON mf.file_sha256 = pf.file_sha256 \
             LIMIT 0",
        )
        .execute(&self.pool)
        .await
        .context("PostgreSQL media_file/path_file/path schema is incompatible")?;
        sqlx::query(
            "SELECT ddp_epi_id, cid, appear_time, mode, color, user_id, content \
             FROM public.dandanplay_danmaku LIMIT 0",
        )
        .execute(&self.pool)
        .await
        .context("PostgreSQL dandanplay_danmaku schema is incompatible")?;
        Ok(())
    }

    /// 读取所有授权文件夹中已完整建立 SHA-256 关联的媒体列表.
    pub(crate) async fn list_paths_with_configs(&self) -> Result<MediaPathList, sqlx::Error> {
        let rows = sqlx::query(
            "SELECT encode(mf.file_sha256, 'hex') AS file_id, p.folder_id, p.related_path, \
             p.file_size, mf.watch_position, mf.video_stream_index, \
             mf.audio_stream_index, mf.subtitle_stream_index, \
             CASE WHEN mf.ddp_epi_id > 0 THEN mf.ddp_epi_id ELSE NULL END AS episode_id \
             FROM public.path AS p \
             JOIN public.path_file AS pf \
               ON pf.folder_id = p.folder_id AND pf.related_path = p.related_path \
             JOIN public.media_file AS mf ON mf.file_sha256 = pf.file_sha256 \
             WHERE p.folder_id = ANY($1::text[]) \
               AND lower(p.related_path) ~ \
                 '\\.(mp4|mkv|avi|mov|m4v|webm|ts|m2ts|mts|wmv|flv|mpg|mpeg|vob|ogv|3gp)$' \
             ORDER BY p.folder_id COLLATE \"C\", p.related_path COLLATE \"C\"",
        )
        .bind(&self.folder_ids)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|row| {
                let path = self.row_path(&row)?;
                let configs = MediaConfigs {
                    position: row.try_get("watch_position")?,
                    video_stream_index: row.try_get("video_stream_index")?,
                    audio_stream_index: row.try_get("audio_stream_index")?,
                    subtitle_stream_index: row.try_get("subtitle_stream_index")?,
                };
                Ok(MediaPathRecord {
                    file_id: row.try_get("file_id")?,
                    path,
                    file_size: row.try_get("file_size")?,
                    configs,
                    episode_id: row.try_get("episode_id")?,
                })
            })
            .collect()
    }

    /// 按 SHA-256 查找所有授权文件夹中稳定排序的源路径副本.
    pub(crate) async fn paths_with_configs_by_id(
        &self,
        file_id: &str,
    ) -> Result<Vec<MediaSourceRecord>, sqlx::Error> {
        let hash = decode_sha256(file_id)?;
        let rows = sqlx::query(
            "SELECT encode(mf.file_sha256, 'hex') AS file_id, p.folder_id, p.related_path, \
             p.file_size AS path_size, mf.file_size AS media_size, \
             mf.watch_position, mf.video_stream_index, mf.audio_stream_index, \
             mf.subtitle_stream_index \
             FROM public.path AS p \
             JOIN public.path_file AS pf \
               ON pf.folder_id = p.folder_id AND pf.related_path = p.related_path \
             JOIN public.media_file AS mf ON mf.file_sha256 = pf.file_sha256 \
             WHERE p.folder_id = ANY($1::text[]) AND pf.file_sha256 = $2 \
             ORDER BY p.folder_id COLLATE \"C\", p.related_path COLLATE \"C\"",
        )
        .bind(&self.folder_ids)
        .bind(hash.to_vec())
        .fetch_all(&self.pool)
        .await?;
        self.map_source_rows(rows)
    }

    /// 按授权文件夹的逻辑路径读取已登记的媒体身份和播放配置.
    pub(crate) async fn source_by_path(&self, path: &Path) -> Result<Option<MediaSourceRecord>, sqlx::Error> {
        let (folder_id, related_path) = self.related_path(path)?;
        let row = sqlx::query(
            "SELECT encode(mf.file_sha256, 'hex') AS file_id, p.folder_id, p.related_path, \
             p.file_size AS path_size, mf.file_size AS media_size, \
             mf.watch_position, mf.video_stream_index, mf.audio_stream_index, \
             mf.subtitle_stream_index \
             FROM public.path AS p \
             JOIN public.path_file AS pf \
               ON pf.folder_id = p.folder_id AND pf.related_path = p.related_path \
             JOIN public.media_file AS mf ON mf.file_sha256 = pf.file_sha256 \
             WHERE p.folder_id = $1 AND p.related_path = $2",
        )
        .bind(folder_id)
        .bind(related_path)
        .fetch_optional(&self.pool)
        .await?;
        row.map(|row| self.map_source_row(row)).transpose()
    }

    /// 批量解析缓存身份对应的路径, 避免逐缓存查询 PostgreSQL.
    pub(crate) async fn sources_by_ids(
        &self,
        file_ids: &[String],
    ) -> Result<Vec<MediaSourceRecord>, sqlx::Error> {
        let hashes = file_ids.iter().map(|file_id| decode_sha256(file_id))
            .collect::<Result<Vec<_>, _>>()?;
        if hashes.is_empty() {
            return Ok(Vec::new());
        }
        let hash_values = hashes.iter().map(|hash| hash.to_vec()).collect::<Vec<_>>();
        let rows = sqlx::query(
            "SELECT encode(mf.file_sha256, 'hex') AS file_id, p.folder_id, p.related_path, \
             p.file_size AS path_size, mf.file_size AS media_size, \
             mf.watch_position, mf.video_stream_index, mf.audio_stream_index, \
             mf.subtitle_stream_index \
             FROM public.path AS p \
             JOIN public.path_file AS pf \
               ON pf.folder_id = p.folder_id AND pf.related_path = p.related_path \
             JOIN public.media_file AS mf ON mf.file_sha256 = pf.file_sha256 \
             WHERE p.folder_id = ANY($1::text[]) AND pf.file_sha256 = ANY($2::bytea[]) \
             ORDER BY pf.file_sha256, p.folder_id COLLATE \"C\", p.related_path COLLATE \"C\"",
        )
        .bind(&self.folder_ids)
        .bind(hash_values)
        .fetch_all(&self.pool)
        .await?;
        self.map_source_rows(rows)
    }

    /// 原子替换当前路径对应内容的观看位置和三个流索引.
    pub(crate) async fn save_configs_by_path(
        &self,
        path: &Path,
        configs: &MediaConfigs,
    ) -> Result<(), sqlx::Error> {
        let (folder_id, related_path) = self.related_path(path)?;
        let updated = sqlx::query_scalar::<_, String>(
            "UPDATE public.media_file AS mf SET \
             watch_position = $3, video_stream_index = $4, \
             audio_stream_index = $5, subtitle_stream_index = $6 \
             FROM public.path AS p \
             JOIN public.path_file AS pf \
               ON pf.folder_id = p.folder_id AND pf.related_path = p.related_path \
             WHERE p.folder_id = $1 AND p.related_path = $2 \
               AND mf.file_sha256 = pf.file_sha256 \
             RETURNING encode(mf.file_sha256, 'hex')",
        )
        .bind(folder_id)
        .bind(related_path)
        .bind(configs.position)
        .bind(configs.video_stream_index)
        .bind(configs.audio_stream_index)
        .bind(configs.subtitle_stream_index)
        .fetch_optional(&self.pool)
        .await?;
        if updated.is_some() {
            Ok(())
        } else {
            Err(sqlx::Error::RowNotFound)
        }
    }

    /// 按 episode ID 读取可渲染弹幕并稳定按出现时间和 cid 排序.
    pub(crate) async fn danmaku(
        &self,
        episode_id: i64,
    ) -> Result<Vec<DanmakuComment>, sqlx::Error> {
        sqlx::query(
            "SELECT appear_time AS time, mode::integer AS mode, color, \
             COALESCE(user_id::text, '') AS sender, cid::text AS comment_id, \
             COALESCE(content, '') AS content \
             FROM public.dandanplay_danmaku \
             WHERE ddp_epi_id = $1 AND appear_time IS NOT NULL \
             ORDER BY appear_time, cid",
        )
        .bind(episode_id)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(|row| {
            let time: f64 = row.try_get("time")?;
            let mode: i32 = row.try_get("mode")?;
            let color: i32 = row.try_get("color")?;
            if !time.is_finite() || time < 0.0 || mode < 0
                || !(0..=0xFF_FFFF).contains(&color)
            {
                return Err(sqlx::Error::Protocol("invalid DandanPlay comment fields".to_owned()));
            }
            Ok(DanmakuComment {
                time,
                mode: u32::try_from(mode)
                    .map_err(|error| sqlx::Error::Protocol(error.to_string()))?,
                color: u32::try_from(color)
                    .map_err(|error| sqlx::Error::Protocol(error.to_string()))?,
                sender: row.try_get("sender")?,
                comment_id: row.try_get("comment_id")?,
                content: row.try_get("content")?,
            })
        })
        .collect()
    }

    /// 校验源文件位于所属挂载目录内且大小同时符合两张索引表.
    pub(crate) async fn resolve_source_file(&self, source: &MediaSourceRecord) -> Result<PathBuf> {
        let (folder_id, _) = self.related_path(&source.path)?;
        let media_root = tokio::fs::canonicalize(&self.media_root)
            .await
            .context("media root is unavailable")?;
        let folder_root = tokio::fs::canonicalize(self.media_root.join(&folder_id))
            .await
            .context("media folder is unavailable")?;
        ensure!(folder_root == media_root.join(&folder_id), "media folder resolves outside its mount");
        let path = tokio::fs::canonicalize(&source.path)
            .await
            .with_context(|| format!("media file is unavailable: {}", source.path.display()))?;
        ensure!(path.starts_with(&folder_root), "media path resolves outside its folder");
        let metadata = tokio::fs::metadata(&path).await?;
        ensure!(metadata.is_file(), "media path is not a regular file");
        ensure!(
            i64::try_from(metadata.len()).ok() == Some(source.path_size)
                && source.path_size == source.media_size,
            "media file size does not match PostgreSQL index"
        );
        Ok(path)
    }

    /// 将数据库逻辑相对路径安全地转换为容器媒体路径.
    fn map_source_row(&self, row: sqlx::postgres::PgRow) -> Result<MediaSourceRecord, sqlx::Error> {
        Ok(MediaSourceRecord {
            file_id: row.try_get("file_id")?,
            path: self.row_path(&row)?,
            path_size: row.try_get("path_size")?,
            media_size: row.try_get("media_size")?,
            configs: MediaConfigs {
                position: row.try_get("watch_position")?,
                video_stream_index: row.try_get("video_stream_index")?,
                audio_stream_index: row.try_get("audio_stream_index")?,
                subtitle_stream_index: row.try_get("subtitle_stream_index")?,
            },
        })
    }

    /// 映射查询结果并拒绝不符合逻辑路径契约的数据库行.
    fn map_source_rows(
        &self,
        rows: Vec<sqlx::postgres::PgRow>,
    ) -> Result<Vec<MediaSourceRecord>, sqlx::Error> {
        rows.into_iter().map(|row| self.map_source_row(row)).collect()
    }

    /// 将已授权数据库行转换为容器媒体路径.
    fn row_path(&self, row: &sqlx::postgres::PgRow) -> Result<PathBuf, sqlx::Error> {
        let folder_id: String = row.try_get("folder_id")?;
        let related_path: String = row.try_get("related_path")?;
        if !self.folder_ids.contains(&folder_id) || !crate::config::valid_folder_id(&folder_id) {
            return Err(sqlx::Error::Protocol("invalid folder_id in PostgreSQL".to_owned()));
        }
        validate_related_path(&related_path)
            .map_err(|_| sqlx::Error::Protocol("invalid related_path in PostgreSQL".to_owned()))?;
        Ok(self.media_root.join(folder_id).join(related_path))
    }

    /// 将容器绝对路径转换为已授权文件夹标识和数据库逻辑相对路径.
    fn related_path(&self, path: &Path) -> Result<(String, String), sqlx::Error> {
        let relative = path.strip_prefix(&self.media_root)
            .map_err(|_| sqlx::Error::Protocol("media path is outside /media".to_owned()))?;
        let value = relative.to_str()
            .ok_or_else(|| sqlx::Error::Protocol("media path must be valid UTF-8".to_owned()))?
            .replace(std::path::MAIN_SEPARATOR, "/");
        validate_related_path(&value)
            .map_err(|_| sqlx::Error::Protocol("invalid media relative path".to_owned()))?;
        let (folder_id, related_path) = value.split_once('/')
            .ok_or_else(|| sqlx::Error::Protocol("media path must include a folder and file".to_owned()))?;
        if !self.folder_ids.iter().any(|id| id == folder_id) {
            return Err(sqlx::Error::Protocol("media folder is not authorized".to_owned()));
        }
        Ok((folder_id.to_owned(), related_path.to_owned()))
    }
}

/// 检查数据库逻辑相对路径不包含绝对地址或目录跳转.
fn validate_related_path(value: &str) -> Result<()> {
    ensure!(
        !value.is_empty()
            && !value.starts_with('/')
            && !value.ends_with('/')
            && !value.contains('\\')
            && !value.contains('\0')
            && !value.split('/').any(|part| part.is_empty() || matches!(part, "." | "..")),
        "invalid database related_path"
    );
    Ok(())
}

/// 将 64 位小写或大写十六进制 SHA-256 解码为 PostgreSQL bytea 值.
fn decode_sha256(value: &str) -> Result<[u8; 32], sqlx::Error> {
    if value.len() != 64 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(sqlx::Error::Protocol("file_id must be a SHA-256 hex string".to_owned()));
    }
    let mut hash = [0; 32];
    for (index, pair) in value.as_bytes().chunks_exact(2).enumerate() {
        let text = std::str::from_utf8(pair)
            .map_err(|error| sqlx::Error::Protocol(error.to_string()))?;
        hash[index] = u8::from_str_radix(text, 16)
            .map_err(|error| sqlx::Error::Protocol(error.to_string()))?;
    }
    Ok(hash)
}
