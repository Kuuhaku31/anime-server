
// library/src/qbittorrent.rs
// 实现 qbittorrent 相关功能

use std::env;
use std::path::PathBuf;


const QB_URL: &str = "QB_URL";
const QB_PORT: &str = "QB_PORT";
const QB_USERNAME: &str = "QB_USERNAME";
const QB_PASSWORD: &str = "QB_PASSWORD";

pub struct QbConfig {
    pub url: String,
    pub port: Option<u16>,
    pub username: Option<String>,
    pub password: Option<String>,
}

impl QbConfig {
    /// 读取统一的 qBittorrent 环境变量.
    pub fn from_env() -> Result<Self, String> {

        // 读取字符串类型的环境变量
        let url = env::var(QB_URL)
            .map_err(|e| e.to_string())?;
        let port = match env::var(QB_PORT) {
            Ok(value) => {
                let port = value.parse::<u16>().map_err(|_| "QB_PORT 必须是有效端口".to_owned())?;
                if port == 0 { return Err("QB_PORT 不能为 0".to_owned()); }
                Some(port)
            }
            Err(env::VarError::NotPresent) => None,
            Err(error) => return Err(format!("读取 QB_PORT 失败: {error}")),
        };
        let username = env::var(QB_USERNAME)
            .map_err(|e| eprintln!("获取 {} 失败: {}", QB_USERNAME, e))
            .ok();
        let password = env::var(QB_PASSWORD)
            .map_err(|e| eprintln!("获取 {} 失败: {}", QB_PASSWORD, e))
            .ok();

        Ok(Self {
            url,
            port,
            username,
            password,
        })
    }

    pub fn print_self(&self) {
        println!("QbConfig {{");
        println!("    url: {:?}", self.url);
        println!("    port: {:?}", self.port);
        println!("    username: {:?}", self.username);
        println!(
            "    password: {}",
            if self.password.is_some() {
                "*****"
            } else {
                "null"
            }
        );
        println!("}}");
    }

    /// 使用配置的端口连接 qBittorrent 并执行登录.
    pub fn create_client_and_login(&self) -> Result<reqwest::blocking::Client, String> {
        let mut url = reqwest::Url::parse(&self.url).map_err(|_| "QB_URL 不是有效的 URL".to_owned())?;
        if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none()
            || !url.username().is_empty() || url.password().is_some()
        {
            return Err("QB_URL 必须是不含凭据的 HTTP 或 HTTPS 地址".to_owned());
        }
        if let Some(port) = self.port {
            if port == 0 { return Err("QB_PORT 不能为 0".to_owned()); }
            url.set_port(Some(port)).map_err(|_| "无法设置 QB_PORT".to_owned())?;
        }
        let client = reqwest::blocking::Client::builder()
        .cookie_store(true)
        .build()
        .map_err(|e| e.to_string())?;
        let _ = client
            .post(format!("{}/api/v2/auth/login", url.as_str().trim_end_matches('/')))
            .form(&[("username", &self.username.as_ref().ok_or("缺少用户名")?), ("password", &self.password.as_ref().ok_or("缺少密码")?)])
            .send()
            // .context("请求 qBittorrent 登录失败").map_err(|e| e.to_string())?
            // .error_for_status()
            // .context("qBittorrent 登录返回错误状态").map_err(|e| e.to_string())?;
            .map_err(|e| e.to_string())?;
        Ok(client)
    }
}

#[derive(Clone)]
pub struct TorrentFileInfo {
    pub relative_path: PathBuf,
    pub progress_complete: bool,
}

pub struct TorrentInfo {
    pub hash_v1: [u8; 20], // primary key
    pub category: Option<String>,
    pub title: Option<String>,
    pub save_path: Option<PathBuf>,

    pub torrent_file_data: Option<Vec<u8>>,
    pub files_info: Option<Vec<TorrentFileInfo>>,
}


impl TorrentInfo {

    pub fn get_file_count(&self) -> usize {
        self.files_info.as_ref().map(|v| v.len()).unwrap_or(0)
    }

    pub fn set_files_info_from_json(&mut self, file_infos: &serde_json::Value) -> Result<(), String> {

        if self.files_info.is_some() { return Err("files_info 已经存在".to_string()); }

        let files_info_array = file_infos.as_array().ok_or("缺少 files_info 字段")?;
        self.files_info = Some(Vec::new());
        for f in files_info_array {
            let relative_path = match f["name"].as_str() {
                Some(s) => PathBuf::from(s),
                None => return Err("缺少 name 字段".to_string()),
            };
            let complete = match f["progress"].as_f64() {
                Some(p) => p == 1.0,
                None => return Err("缺少 progress 字段".to_string()),
            };
            self.files_info.as_mut().unwrap().push(TorrentFileInfo {
                relative_path,
                progress_complete: complete,
            });
        }

        Ok(())
    }

    pub fn new_from_json(torrent_info: &serde_json::Value) -> Result<Self, String> {

        let hash_v1_str = torrent_info["infohash_v1"].as_str().ok_or("缺少 infohash_v1 字段")?;
        let mut hash_v1 = [0u8; 20];
        for (i, byte) in hash_v1_str.as_bytes().chunks(2).enumerate() {
            if i < 20 {
                hash_v1[i] = match u8::from_str_radix(&String::from_utf8_lossy(byte), 16) {
                    Ok(b) => b,
                    Err(e) => return Err(format!("解析 hash_v1 失败: {}", e)),
                };
            }
        }

        let category = torrent_info["category"].as_str().map(|s| s.to_string());
        let save_path = torrent_info["save_path"].as_str().map(|s| PathBuf::from(s));
        let title = torrent_info["name"].as_str().map(|s| s.to_string());

        Ok(Self {
            hash_v1,
            category,
            save_path,
            title,
            torrent_file_data: None,
            files_info: None,
        })
    }

    pub fn to_json(&self) -> serde_json::Value {
        let hash_v1_str = self
            .hash_v1
            .iter()
            .map(|b| format!("{:02x}", b))
            .collect::<String>();
        let category_str = self.category.as_deref().unwrap_or("null");
        let title_str = self.title.as_deref().unwrap_or("null");
        let save_path_str = self
            .save_path
            .as_deref()
            .map(|p| p.to_string_lossy())
            .unwrap_or("null".into());

        serde_json::json!({
            "hash_v1": hash_v1_str,
            "category": category_str,
            "title": title_str,
            "save_path": save_path_str,
            "torrent_file_data_size": self.torrent_file_data.as_ref().map(|data| data.len()).unwrap_or(0),
            "files_info": self.files_info.as_ref().map(|file_infos| {
                file_infos.iter().map(|f| {
                    serde_json::json!({
                        "relative_path": f.relative_path,
                        "is_complete": f.progress_complete
                    })
                }).collect::<Vec<_>>()
            }).unwrap_or(Vec::new())
        })
    }
}

impl Eq for TorrentInfo {}
impl PartialEq for TorrentInfo {
    fn eq(&self, other: &Self) -> bool {
        self.hash_v1 == other.hash_v1
    }
}

// 获取全部种子信息并构建种子对象列表.
pub fn get_torrents_info(
    client: &reqwest::blocking::Client,
    url: &str,
) -> Result<Vec<TorrentInfo>, String> {
    let response = client
        .get(format!("{url}/api/v2/torrents/info"))
        .send()
        // .context("请求种子信息失败")?
        // .error_for_status()
        .map_err(|e| format!("种子信息返回错误状态: {e:?}"))?
        .json::<serde_json::Value>()
        .map_err(|e| format!("解析种子信息响应失败: {e:?}"))?;
    response
        .as_array()
        .ok_or_else(|| "种子信息响应不是数组".to_string())?
        .iter()
        .enumerate()
        .map(|(index, value)| {
            TorrentInfo::new_from_json(value)
                .map_err(|e| format!("解析第 {} 个种子信息失败: {e:?}", index + 1))
        })
        .collect()
}