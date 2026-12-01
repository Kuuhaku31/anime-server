
// servers/media_watch/backend/src/config.rs
// 从进程环境读取并校验服务, PostgreSQL 和弹幕默认配置.

use std::{collections::BTreeMap, env};

use anyhow::{bail, ensure, Context, Result};

#[cfg(test)]
#[path = "../tests/config.rs"]
mod tests;

/// 保存 anime-server 启动所需的环境配置.
#[derive(Clone)]
pub(crate) struct AppConfigManager {
    /// 媒体探测, 编码和校验共用的最大进程名额.
    pub(crate) max_processes: usize,
    /// 单个编码任务的基础线程数.
    pub(crate) ffmpeg_threads: usize,
    /// 所有编码任务共用的线程预算.
    pub(crate) max_total_ffmpeg_threads: usize,
    /// 媒体子进程产出首个结果的超时时间秒数.
    pub(crate) startup_timeout_seconds: u64,
    /// 服务端提供给新浏览器会话的弹幕显示默认值.
    pub(crate) danmaku: DanmakuSettings,
    /// PostgreSQL 连接参数, 密码不会进入日志或序列化数据.
    pub(crate) postgres: PostgresConfig,
    /// 允许媒体查询使用的文件夹标识.
    pub(crate) folder_ids: Vec<String>,
}

/// 保存由环境变量配置的 PostgreSQL 连接参数.
#[derive(Clone)]
pub(crate) struct PostgresConfig {
    /// PostgreSQL 主机名或 IP 地址.
    pub(crate) host: String,
    /// PostgreSQL TCP 端口.
    pub(crate) port: u16,
    /// PostgreSQL 用户名.
    pub(crate) username: String,
    /// PostgreSQL 密码.
    pub(crate) password: String,
    /// PostgreSQL 数据库名.
    pub(crate) database: String,
}

/// 描述前端画面弹幕显示的完整默认设置.
#[derive(Debug, Clone, serde::Serialize)]
pub(crate) struct DanmakuSettings {
    /// 是否默认在视频画面显示已加载弹幕.
    pub(crate) enabled: bool,
    /// 使用 CSS 像素表示的弹幕字号.
    pub(crate) font_size: f64,
    /// 文字边缘描边的 CSS 像素宽度.
    pub(crate) outline_width: f64,
    /// 填充和描边共用的不透明度.
    pub(crate) opacity: f64,
    /// 滚动弹幕可使用的画面高度百分比.
    pub(crate) display_area_percent: f64,
    /// 加到视频时间的秒数, 正值使弹幕提前显示.
    pub(crate) time_offset_seconds: f64,
}

/// 为独立媒体管理器测试提供非生产连接参数和稳定运行默认值.
impl Default for AppConfigManager {
    fn default() -> Self {
        Self {
            max_processes: 2,
            ffmpeg_threads: 2,
            max_total_ffmpeg_threads: 16,
            startup_timeout_seconds: 90,
            danmaku: DanmakuSettings {
                enabled: true,
                font_size: 28.0,
                outline_width: 1.5,
                opacity: 0.9,
                display_area_percent: 75.0,
                time_offset_seconds: 0.0,
            },
            postgres: PostgresConfig {
                host: "127.0.0.1".to_owned(),
                port: 5432,
                username: "test".to_owned(),
                password: "test".to_owned(),
                database: "test".to_owned(),
            },
            folder_ids: vec!["test".to_owned()],
        }
    }
}

impl AppConfigManager {
    /// 从容器进程环境读取所有运行配置并拒绝缺失或非法参数.
    pub(crate) fn load() -> Result<Self> {
        let postgres = PostgresConfig {
            host: required_environment("PG_HOST")?,
            port: required_environment("PG_PORT")?.parse::<u16>()
                .context("PG_PORT must be a valid TCP port")?,
            username: required_environment("PG_USER")?,
            password: required_environment("PG_PASSWORD")?,
            database: required_environment("PG_DB")?,
        };
        ensure!(postgres.port > 0, "PG_PORT must not be zero");

        let folders: BTreeMap<String, String> = serde_json::from_str(&required_environment("FOLDER_IDS")?)
            .context("FOLDER_IDS must be a JSON object mapping IDs to paths")?;
        ensure!(!folders.is_empty(), "FOLDER_IDS must not be empty");
        for id in folders.keys() {
            ensure!(valid_folder_id(id), "FOLDER_IDS contains an invalid folder ID");
        }

        let config = Self {
            max_processes: environment_or("MEDIA_WATCH_MAX_PROCESSES", "2")?
                .parse().context("MEDIA_WATCH_MAX_PROCESSES must be an integer")?,
            ffmpeg_threads: environment_or("MEDIA_WATCH_FFMPEG_THREADS", "2")?
                .parse().context("MEDIA_WATCH_FFMPEG_THREADS must be an integer")?,
            max_total_ffmpeg_threads: environment_or("MEDIA_WATCH_MAX_TOTAL_FFMPEG_THREADS", "16")?
                .parse().context("MEDIA_WATCH_MAX_TOTAL_FFMPEG_THREADS must be an integer")?,
            startup_timeout_seconds: environment_or("MEDIA_WATCH_STARTUP_TIMEOUT_SECONDS", "90")?
                .parse().context("MEDIA_WATCH_STARTUP_TIMEOUT_SECONDS must be an integer")?,
            danmaku: DanmakuSettings {
                enabled: environment_or("MEDIA_WATCH_DANMAKU_ENABLED", "true")?
                    .parse().context("MEDIA_WATCH_DANMAKU_ENABLED must be true or false")?,
                font_size: environment_or("MEDIA_WATCH_DANMAKU_FONT_SIZE", "28")?
                    .parse().context("MEDIA_WATCH_DANMAKU_FONT_SIZE must be a number")?,
                outline_width: environment_or("MEDIA_WATCH_DANMAKU_OUTLINE_WIDTH", "1.5")?
                    .parse().context("MEDIA_WATCH_DANMAKU_OUTLINE_WIDTH must be a number")?,
                opacity: environment_or("MEDIA_WATCH_DANMAKU_OPACITY", "0.9")?
                    .parse().context("MEDIA_WATCH_DANMAKU_OPACITY must be a number")?,
                display_area_percent: environment_or("MEDIA_WATCH_DANMAKU_DISPLAY_AREA_PERCENT", "75")?
                    .parse().context("MEDIA_WATCH_DANMAKU_DISPLAY_AREA_PERCENT must be a number")?,
                time_offset_seconds: environment_or("MEDIA_WATCH_DANMAKU_TIME_OFFSET_SECONDS", "0")?
                    .parse().context("MEDIA_WATCH_DANMAKU_TIME_OFFSET_SECONDS must be a number")?,
            },
            postgres,
            folder_ids: folders.into_keys().collect(),
        };
        config.validate()?;
        Ok(config)
    }

    /// 校验进程预算, 启动超时和弹幕默认值.
    pub(crate) fn validate(&self) -> Result<()> {
        ensure!(
            (2..=16).contains(&self.max_processes),
            "MEDIA_WATCH_MAX_PROCESSES must be 2..16, including one reserved validation slot"
        );
        ensure!((1..=32).contains(&self.ffmpeg_threads), "MEDIA_WATCH_FFMPEG_THREADS must be 1..32");
        ensure!(
            (self.ffmpeg_threads..=256).contains(&self.max_total_ffmpeg_threads),
            "MEDIA_WATCH_MAX_TOTAL_FFMPEG_THREADS must be between MEDIA_WATCH_FFMPEG_THREADS and 256"
        );
        ensure!(
            (10..=600).contains(&self.startup_timeout_seconds),
            "MEDIA_WATCH_STARTUP_TIMEOUT_SECONDS must be 10..600"
        );
        self.danmaku.validate()
    }
}

/// 校验媒体文件夹标识仅包含允许的 ASCII 字符.
pub(crate) fn valid_folder_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64
        && id.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
}

impl DanmakuSettings {
    /// 拒绝非有限数字和超出画面布局支持范围的默认设置.
    pub(crate) fn validate(&self) -> Result<()> {
        for (name, value, minimum, maximum) in [
            ("MEDIA_WATCH_DANMAKU_FONT_SIZE", self.font_size, 12.0, 72.0),
            ("MEDIA_WATCH_DANMAKU_OUTLINE_WIDTH", self.outline_width, 0.0, 6.0),
            ("MEDIA_WATCH_DANMAKU_OPACITY", self.opacity, 0.1, 1.0),
            ("MEDIA_WATCH_DANMAKU_DISPLAY_AREA_PERCENT", self.display_area_percent, 10.0, 100.0),
            ("MEDIA_WATCH_DANMAKU_TIME_OFFSET_SECONDS", self.time_offset_seconds, -120.0, 120.0),
        ] {
            ensure!(
                value.is_finite() && (minimum..=maximum).contains(&value),
                "{name} must be a finite number between {minimum} and {maximum}"
            );
        }
        Ok(())
    }
}

impl std::fmt::Debug for PostgresConfig {
    /// 显示非敏感连接选项并隐藏 PostgreSQL 密码.
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("PostgresConfig")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("username", &self.username)
            .field("password", &"<redacted>")
            .field("database", &self.database)
            .finish()
    }
}

/// 读取必需的 UTF-8 环境变量, 错误中只包含变量名.
fn required_environment(name: &str) -> Result<String> {
    let value = env::var(name).with_context(|| format!("{name} must be set"))?;
    ensure!(!value.trim().is_empty(), "{name} must not be blank");
    Ok(value)
}

/// 读取可选环境变量, 未设置时使用代码内默认值.
fn environment_or(name: &str, default: &str) -> Result<String> {
    match env::var(name) {
        Ok(value) => Ok(value),
        Err(env::VarError::NotPresent) => Ok(default.to_owned()),
        Err(env::VarError::NotUnicode(_)) => bail!("{name} must contain valid UTF-8"),
    }
}
