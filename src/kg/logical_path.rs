
// src/kg/logical_path.rs
// 校验逻辑路径并在配置根目录与本机路径之间转换.

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::path::{Component, PathBuf};

use anyhow::{Context, Result, bail};

/// 表示一个配置好的媒体根目录.
#[derive(Debug, Clone)]
pub(crate) struct MediaFolder {
    /// 用于数据库逻辑路径的稳定标识.
    pub(crate) id: String,
    /// 当前运行主机上可访问的根目录.
    pub(crate) root: PathBuf,
    /// 用于比较 qBittorrent 路径的规范化根目录文本.
    normalized_root: String,
    /// 指示根目录是否采用 Windows 盘符路径.
    windows_style: bool,
}

/// 表示由文件夹标识和相对路径组成的逻辑地址.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct LogicalPath {
    /// 配置的媒体根目录标识.
    pub(crate) folder_id: String,
    /// 使用正斜杠分隔的相对地址.
    pub(crate) related_path: String,
}

/// 表示已解析并校验的媒体根目录集合.
#[derive(Debug, Clone)]
pub(crate) struct MediaFolders {
    /// 以稳定文件夹标识排序的根目录.
    folders: Vec<MediaFolder>,
}

impl MediaFolders {
    /// 从 JSON 对象解析文件夹标识和根目录映射.
    pub(crate) fn parse(json: &str) -> Result<Self> {
        let configured: BTreeMap<String, String> =
            serde_json::from_str(json).context("MEDIA_FOLDERS 必须是 JSON 对象")?;
        if configured.is_empty() {
            bail!("MEDIA_FOLDERS 至少需要一个文件夹");
        }

        let folders = configured.into_iter()
            .map(|(id, root)| MediaFolder::new(id, root))
            .collect::<Result<Vec<_>>>()?;
        Ok(Self { folders })
    }

    /// 按文件夹标识查找已配置的根目录.
    pub(crate) fn get(&self, id: &str) -> Option<&MediaFolder> {
        self.folders.iter().find(|folder| folder.id == id)
    }

    /// 将 qBittorrent 或本机绝对路径文本解析为匹配的逻辑路径.
    pub(crate) fn from_absolute_text(&self, absolute: &str) -> Result<LogicalPath> {
        let (normalized, input_windows_style) = normalize_absolute(absolute)?;
        let mut matches = self.folders.iter()
            .filter_map(|folder| {
                let comparable = if input_windows_style || folder.windows_style {
                    normalized.eq_ignore_ascii_case(&folder.normalized_root)
                        .then_some((folder, String::new()))
                        .or_else(|| {
                            let prefix = format!("{}/", folder.normalized_root.trim_end_matches('/'));
                            normalized.get(..prefix.len())
                                .filter(|value| value.eq_ignore_ascii_case(&prefix))
                                .map(|_| (folder, normalized[prefix.len()..].to_owned()))
                        })
                } else {
                    let root = folder.normalized_root.trim_end_matches('/');
                    if normalized == root {
                        Some((folder, String::new()))
                    } else {
                        let prefix = format!("{root}/");
                        normalized.strip_prefix(&prefix)
                            .map(|relative| (folder, relative.to_owned()))
                    }
                };
                comparable
            })
            .collect::<Vec<_>>();
        matches.sort_by_key(|(folder, relative)| (folder.normalized_root.len(), relative.len()));
        let Some((folder, related_path)) = matches.pop() else {
            bail!("绝对路径不属于任何 MEDIA_FOLDERS 根目录: {absolute}");
        };
        let related_path = validate_related_path(&related_path)?;
        Ok(LogicalPath {
            folder_id: folder.id.clone(),
            related_path,
        })
    }

    /// 将逻辑路径还原为当前主机上的文件系统路径.
    pub(crate) fn to_absolute(&self, logical: &LogicalPath) -> Result<PathBuf> {
        let folder = self.get(&logical.folder_id)
            .with_context(|| format!("MEDIA_FOLDERS 未配置文件夹 {}", logical.folder_id))?;
        let relative = validate_related_path(&logical.related_path)?;
        let path = relative.split('/')
            .fold(folder.root.clone(), |base, segment| base.join(segment));
        if !path.starts_with(&folder.root) {
            bail!("逻辑路径超出配置根目录: {}/{}", logical.folder_id, relative);
        }
        Ok(path)
    }
}

impl MediaFolder {
    /// 校验单个文件夹标识和根目录.
    fn new(id: String, root: String) -> Result<Self> {
        if id.is_empty() || id.len() > 64
            || !id.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
        {
            bail!("MEDIA_FOLDERS 文件夹标识必须是 1 到 64 个 ASCII 字母, 数字, 下划线或连字符");
        }
        let (normalized_root, windows_style) = normalize_absolute(&root)
            .with_context(|| format!("MEDIA_FOLDERS 文件夹 {id} 的根目录无效"))?;
        let root_path = host_path(&normalized_root, windows_style);
        if root_path.components().any(|part| part == Component::ParentDir) {
            bail!("MEDIA_FOLDERS 文件夹 {id} 的根目录不能包含 '..'");
        }
        let normalized_root = if normalized_root == "/" || normalized_root.ends_with(":/") {
            normalized_root
        } else {
            normalized_root.trim_end_matches('/').to_owned()
        };
        Ok(Self {
            id,
            root: root_path,
            normalized_root,
            windows_style,
        })
    }
}

/// 校验并规范化正斜杠分隔的相对路径.
pub(crate) fn validate_related_path(value: &str) -> Result<String> {
    if value.is_empty() || value.starts_with('/') || value.ends_with('/')
        || value.contains('\\') || value.contains('\0')
    {
        bail!("related_path 必须是非空且不带首尾斜杠的正斜杠路径");
    }
    if value.split('/').any(|part| part.is_empty() || matches!(part, "." | "..")) {
        bail!("related_path 不能包含空路径段, '.' 或 '..'");
    }
    Ok(value.to_owned())
}

/// 将本机或 Windows 绝对路径转换为统一的比较文本.
fn normalize_absolute(value: &str) -> Result<(String, bool)> {
    if value.is_empty() || value.contains('\0') {
        bail!("绝对路径不能为空或包含 NUL");
    }
    let replaced = value.replace('\\', "/");
    let bytes = replaced.as_bytes();
    let windows_style = bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && bytes[2] == b'/';
    let absolute = replaced.starts_with('/') || windows_style;
    if !absolute {
        bail!("路径必须是绝对路径: {value}");
    }
    if replaced.split('/').any(|part| part == "." || part == "..") {
        bail!("绝对路径不能包含 '.' 或 '..' 路径段: {value}");
    }
    let normalized = if cfg!(unix) && windows_style {
        let drive = (bytes[0] as char).to_ascii_lowercase();
        format!("/mnt/{drive}/{}", &replaced[3..])
    } else {
        replaced
    };
    let normalized = if normalized == "/" || normalized.ends_with(":/") {
        normalized
    } else {
        normalized.trim_end_matches('/').to_owned()
    };
    Ok((normalized, windows_style))
}

/// 根据当前操作系统将规范化根目录转换为本机路径.
fn host_path(normalized: &str, windows_style: bool) -> PathBuf {
    if cfg!(windows) && windows_style {
        PathBuf::from(normalized.replace('/', "\\"))
    } else {
        PathBuf::from(normalized)
    }
}
