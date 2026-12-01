
// tools/bin/media.rs
// 调用共享媒体索引库为指定目录计算哈希并更新数据库.

use std::collections::HashSet;

use anyhow::{Context, Result, bail};
use anime_tool::kg::{
    index::{self, IndexProgress},
    logical_path::MediaFolders,
    utils,
};

/// 读取命令参数并在同步失败时返回非零退出码.
fn main() {
    if let Err(error) = run() {
        eprintln!("媒体索引失败: {error:#}");
        std::process::exit(1);
    }
}

/// 校验文件夹参数并调用共享库完成哈希计算和索引写入.
fn run() -> Result<()> {
    let env = utils::EnvConfig::load(false)?;
    let folders = MediaFolders::parse(&env.folder_ids_json()?)?;
    let folder_ids = std::env::args().skip(1).collect::<Vec<_>>();
    if folder_ids.is_empty() {
        bail!("用法: media <folder_id...>");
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
    let progress = utils::progress_bar(0, utils::SYNC_PROGRESS_TEMPLATE, Some("媒体哈希索引"))?;
    let summary = index::hash_and_sync(
        &mut db,
        &folders,
        &folder_ids,
        &|| false,
        &|event: IndexProgress| {
            progress.set_length(event.total);
            progress.set_position(progress.position().max(event.completed));
            progress.set_message(match event.phase {
                index::IndexPhase::Hashing => event.folder_id.zip(event.related_path)
                    .map_or_else(|| "计算媒体哈希".to_owned(), |(folder, path)| format!("{folder}/{path}")),
                index::IndexPhase::WritingHashes => "写入哈希数据库".to_owned(),
                _ => "处理媒体索引".to_owned(),
            });
            if let Some(failure) = event.failure {
                eprintln!(
                    "跳过媒体文件 {}/{}: {}",
                    failure.folder_id, failure.related_path, failure.message
                );
            }
        },
    ).context("媒体哈希和索引失败")?;
    progress.finish_with_message("媒体文件检查完成");
    if summary.worker_count > 0 {
        println!("媒体哈希并行线程数: {}", summary.worker_count);
    } else {
        println!("指定文件夹中没有需要索引的媒体文件");
        return Ok(());
    }
    println!(
        "媒体索引完成: 成功 {}, 失败 {}",
        summary.hashes_succeeded, summary.hashes_failed
    );
    if summary.hashes_failed > 0 {
        bail!("{} 个媒体文件处理失败, 其余成功记录已提交", summary.hashes_failed);
    }
    Ok(())
}
