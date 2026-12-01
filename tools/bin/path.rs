
// tools/bin/path.rs
// 调用共享媒体索引库扫描目录并同步逻辑路径元数据.

use std::collections::HashSet;

use anyhow::{Context, Result, bail};
use anime_tool::kg::{
    index::{self, IndexProgress},
    logical_path::MediaFolders,
    utils,
};

/// 读取命令参数并在错误时返回非零退出码.
fn main() {
    if let Err(error) = run() {
        eprintln!("路径同步失败: {error:#}");
        std::process::exit(1);
    }
}

/// 扫描指定文件夹并调用共享库原子同步路径表.
fn run() -> Result<()> {
    let env = utils::EnvConfig::load(false)?;
    let folders = MediaFolders::parse(&env.folder_ids_json()?)?;
    let folder_ids = std::env::args().skip(1).collect::<Vec<_>>();
    if folder_ids.is_empty() {
        bail!("用法: path <folder_id...>");
    }
    let mut seen = HashSet::new();
    for folder_id in &folder_ids {
        if !seen.insert(folder_id) {
            bail!("folder_id 重复: {folder_id}");
        }
        if folders.get(folder_id).is_none() {
            bail!("FOLDER_IDS 未配置 folder_id: {folder_id}");
        }
    }

    let mut db = env.connect_configured()?;
    let progress = utils::progress_bar(0, utils::SYNC_PROGRESS_TEMPLATE, Some("扫描媒体路径"))?;
    let summary = index::scan_and_sync(
        &mut db,
        &folders,
        &folder_ids,
        &|| false,
        &|event: IndexProgress| {
            progress.set_message(match event.phase {
                index::IndexPhase::Scanning => event.folder_id.zip(event.related_path)
                    .map_or_else(|| "扫描媒体路径".to_owned(), |(folder, path)| format!("{folder}/{path}")),
                index::IndexPhase::SyncingPaths => "同步路径数据库".to_owned(),
                _ => "处理路径索引".to_owned(),
            });
            if event.phase == index::IndexPhase::SyncingPaths {
                progress.set_length(event.paths_scanned);
                progress.set_position(event.completed);
            }
        },
    ).context("路径扫描和同步失败")?;
    progress.finish_with_message("路径扫描和同步完成");
    println!(
        "路径同步完成: 文件夹 {}, 扫描 {}, 新增或更新 {}, 删除 {}",
        folder_ids.len(), summary.paths_scanned, summary.paths_synced, summary.paths_deleted
    );
    Ok(())
}
