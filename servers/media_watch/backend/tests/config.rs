
// servers/media_watch/backend/tests/config.rs
// 验证环境配置中的服务资源和弹幕默认值约束.

use super::*;

/// 只接受有效服务预算和有效弹幕设置.
#[test]
fn validates_runtime_budgets_and_danmaku_defaults() {
    let config = AppConfigManager::default();
    assert!(config.validate().is_ok());

    let invalid_processes = AppConfigManager { max_processes: 1, ..AppConfigManager::default() };
    assert!(invalid_processes.validate().is_err());

    let invalid_threads = AppConfigManager { ffmpeg_threads: 0, ..AppConfigManager::default() };
    assert!(invalid_threads.validate().is_err());

    let invalid_danmaku = AppConfigManager {
        danmaku: DanmakuSettings {
            font_size: f64::NAN,
            ..AppConfigManager::default().danmaku
        },
        ..AppConfigManager::default()
    };
    assert!(invalid_danmaku.validate().is_err());
}
