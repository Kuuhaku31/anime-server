
// src/bin/path.rs
// 全量扫描指定媒体文件夹并同步逻辑路径元数据.

use std::collections::HashSet;
use std::fs;
use std::path::{Component, Path};
use std::time::SystemTime;

use anyhow::{Context, Result, bail};
use chrono::{DateTime, Utc};

#[path = "../kg/utils.rs"]
mod utils;
#[path = "../kg/logical_path.rs"]
mod logical_path;

use logical_path::{LogicalPath, MediaFolder, MediaFolders};

/// 批量写入数据库时每次处理的路径数量.
const DB_BATCH_SIZE: usize = 1000;

/// 描述一次完整扫描发现的文件元数据.
struct ScannedPath {
    /// 文件在数据库中的逻辑地址.
    logical: LogicalPath,
    /// 文件当前字节数.
    file_size: i64,
    /// 文件系统提供的最后修改时间.
    edited_time: Option<SystemTime>,
    /// 文件系统提供的创建时间.
    created_time: Option<SystemTime>,
}

/// 读取命令参数并在错误时返回非零退出码.
fn main() {
    if let Err(error) = run() {
        eprintln!("路径同步失败: {error:#}");
        std::process::exit(1);
    }
}

/// 扫描指定文件夹, 成功完成扫描后再原子同步路径表.
fn run() -> Result<()> {
    let env = utils::EnvConfig::load(false)?;
    let folders = MediaFolders::parse(&env.media_folders_json()?)?;
    let requested = std::env::args().skip(1).collect::<Vec<_>>();
    if requested.is_empty() {
        bail!("用法: path <folder_id...>");
    }

    let mut seen = HashSet::new();
    let mut selected = Vec::with_capacity(requested.len());
    for id in requested {
        if !seen.insert(id.clone()) {
            bail!("folder_id 重复: {id}");
        }
        let folder = folders.get(&id)
            .with_context(|| format!("MEDIA_FOLDERS 未配置 folder_id: {id}"))?;
        selected.push(folder);
    }

    let mut scans = Vec::with_capacity(selected.len());
    for folder in selected {
        let files = scan_folder(folder)?;
        println!("扫描完成: folder_id={}, 文件数={}", folder.id, files.len());
        scans.push((folder, files));
    }

    let mut db = env.connect_configured()?;
    let mut tx = db.transaction().context("开始路径同步事务失败")?;
    let upsert = tx.prepare(utils::sql!("path/upsert_paths.sql"))
        .context("准备写入路径元数据失败")?;
    let delete = tx.prepare(utils::sql!("path/delete_stale.sql"))
        .context("准备删除失效路径失败")?;
    let mut inserted_or_updated = 0u64;
    let mut deleted = 0u64;

    for (folder, files) in &scans {
        let ids = files.iter().map(|file| file.logical.folder_id.as_str()).collect::<Vec<_>>();
        let paths = files.iter().map(|file| file.logical.related_path.as_str()).collect::<Vec<_>>();
        let sizes = files.iter().map(|file| file.file_size).collect::<Vec<_>>();
        let edited = files.iter().map(|file| file.edited_time.map(DateTime::<Utc>::from))
            .collect::<Vec<_>>();
        let created = files.iter().map(|file| file.created_time.map(DateTime::<Utc>::from))
            .collect::<Vec<_>>();

        for start in (0..files.len()).step_by(DB_BATCH_SIZE) {
            let end = (start + DB_BATCH_SIZE).min(files.len());
            inserted_or_updated += tx.execute(&upsert, &[
                &&ids[start..end], &&paths[start..end], &&sizes[start..end],
                &&edited[start..end], &&created[start..end],
            ]).with_context(|| format!("写入 folder_id={} 的路径失败", folder.id))?;
        }
        deleted += tx.execute(&delete, &[&folder.id, &paths])
            .with_context(|| format!("删除 folder_id={} 的失效路径失败", folder.id))?;
    }

    tx.commit().context("提交路径同步事务失败")?;
    println!(
        "路径同步完成: 文件夹 {}, 新增或更新 {}, 删除 {}",
        scans.len(), inserted_or_updated, deleted
    );
    Ok(())
}

/// 完整递归扫描一个根目录, 遇到读取错误时不返回部分结果.
fn scan_folder(folder: &MediaFolder) -> Result<Vec<ScannedPath>> {
    if !folder.root.is_dir() {
        bail!("媒体根目录不存在或不是目录: {}", folder.root.display());
    }
    let mut pending = vec![folder.root.clone()];
    let mut files = Vec::new();
    while let Some(directory) = pending.pop() {
        let entries = fs::read_dir(&directory)
            .with_context(|| format!("读取目录失败: {}", directory.display()))?;
        for entry in entries {
            let entry = entry.with_context(|| format!("读取目录项失败: {}", directory.display()))?;
            let path = entry.path();
            let file_type = entry.file_type()
                .with_context(|| format!("读取文件类型失败: {}", path.display()))?;
            if file_type.is_dir() {
                pending.push(path);
                continue;
            }
            if !file_type.is_file() {
                continue;
            }

            let metadata = entry.metadata()
                .with_context(|| format!("读取文件元数据失败: {}", path.display()))?;
            let relative = path.strip_prefix(&folder.root)
                .with_context(|| format!("文件超出媒体根目录: {}", path.display()))?;
            let related_path = relative_path_text(relative)?;
            let logical = LogicalPath {
                folder_id: folder.id.clone(),
                related_path,
            };
            files.push(ScannedPath {
                logical,
                file_size: i64::try_from(metadata.len())
                    .with_context(|| format!("文件大小超出数据库范围: {}", path.display()))?,
                edited_time: metadata.modified().ok(),
                created_time: metadata.created().ok(),
            });
        }
    }
    files.sort_unstable_by(|left, right| {
        left.logical.related_path.cmp(&right.logical.related_path)
    });
    Ok(files)
}

/// 将本机相对路径转换为数据库要求的 UTF-8 正斜杠格式.
fn relative_path_text(path: &Path) -> Result<String> {
    let mut parts = Vec::new();
    for component in path.components() {
        match component {
            Component::Normal(value) => parts.push(
                value.to_str().context("路径包含非 UTF-8 文件名")?
            ),
            _ => bail!("扫描结果包含非普通相对路径: {}", path.display()),
        }
    }
    let value = parts.join("/");
    logical_path::validate_related_path(&value)
        .with_context(|| format!("文件路径不符合逻辑路径格式: {}", path.display()))
}
