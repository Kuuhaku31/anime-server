
// servers/media_watch/backend/src/constants.rs
// 定义容器目录和稳定媒体编码契约.

/// 只读媒体根目录.
pub(crate) const VIDEO_ROOT: &str = "/media";
/// HLS 播放缓存根目录, 由 Docker named volume 持久化.
pub(crate) const CACHE_DIR: &str = "/cache";
/// 字幕渲染必需的 CJK 回退字体.
pub(crate) const FALLBACK_FONT: &str = "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc";
/// 编码或续接契约不兼容时升级此版本以隔离旧缓存.
pub(crate) const CACHE_VERSION: &str = "sha256-h264-high-yuv420p-aac-fmp4-v3";
