
// library/src/lib.rs
// 导出多个工具命令共享的媒体, 数据, 缓存和格式处理代码.

pub mod api;
pub mod ass;
pub mod ass_merge;
pub mod cache;
pub mod cli;
pub mod config;
pub mod danmaku;
pub mod media;
pub mod mikan;
pub mod prepare;

// Markdown/JSON 共通工具库, 供各个命令行程序复用.
pub mod json_path;
pub mod markdown;
pub mod sqlite;

pub mod qbittorrent;
pub mod postgres;

pub mod kg;

pub mod dandanplay;
pub mod utils;