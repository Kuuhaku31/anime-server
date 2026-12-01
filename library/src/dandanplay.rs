
// library/src/dandanplay.rs
// 提供 Dandanplay 签名请求客户端和批处理请求间隔配置.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use reqwest::{
    StatusCode,
    blocking::{Client as HttpClient, Response},
    header::{ACCEPT, HeaderMap, HeaderValue, USER_AGENT},
};
use sha2::{Digest, Sha256};
use url::Url;


pub type DdpEpiId = u64;

/// 发送带 Dandanplay 签名认证的番剧详情和文件匹配请求.
pub struct DdpApiClient {
    client:    HttpClient,  // 设置超时和重定向策略的 HTTP 客户端.
    appid:     String,      // Dandanplay 应用 ID.
    appsecret: String,      // Dandanplay 应用密钥.
    api_base:  String,      // Dandanplay API 基础地址.
    delay:     Duration,    // 批处理调用方在相邻请求之间使用的等待时间.
}

impl DdpApiClient {
    /// 使用共享配置创建 Dandanplay API 客户端.
    pub fn new(
        appid:     String,
        appsecret: String,
        timeout:   Duration,
        api_base: &str,
        delay:     Duration,
    ) -> Result<Self> {
        let parsed_base = Url::parse(api_base).context("Dandanplay API 基础地址无效")?;
        if !matches!(parsed_base.scheme(), "http" | "https") || parsed_base.host_str().is_none() {
            bail!("Dandanplay API 基础地址必须是 HTTP 或 HTTPS URL");
        }
        let client = HttpClient::builder()
        .user_agent("anime-tool/0.1")
        .redirect(reqwest::redirect::Policy::limited(10))
        .timeout(timeout)
        .build()
        .context("创建 Dandanplay HTTP 客户端失败")?;
        let api_base = api_base.trim_end_matches('/').to_owned();
        Ok(Self { client, appid, appsecret, api_base, delay })
    }

    /// 返回批处理调用方使用的请求间隔, 不在请求方法内自动等待.
    pub fn delay(&self) -> Duration { self.delay }

    /// 获取指定动画的详情和剧集列表响应正文.
    pub fn anime(&self, anime_id: i64) -> Result<String> {
        let api_path = format!("/api/v2/bangumi/{anime_id}");
        let response = self.client
            .get(format!("{}{api_path}", self.api_base))
            .headers(self.signed_headers(&api_path)?)
            .send()
            .context("请求 Dandanplay 番剧详情 API 失败")?;
        Self::check_response(response, &api_path)
    }

    /// 获取剧集弹幕, 默认同时请求第三方关联弹幕且不转换简繁体.
    pub fn danmaku(&self, episode_id: DdpEpiId, from: i64) -> Result<String> {
        let api_path = format!("/api/v2/comment/{episode_id}");
        let response = self.client
            .get(format!("{}{api_path}", self.api_base))
            .query(&[
                ("from", from.to_string()),
                ("withRelated", "true".to_owned()),
                ("chConvert", "0".to_owned()),
            ])
            .headers(self.signed_headers(&api_path)?)
            .send()
            .context("请求 Dandanplay 弹幕 API 失败")?;
        Self::check_response(response, &api_path)
    }

    /// 使用文件名前缀, 前 16 MiB MD5 和字节数请求精确哈希匹配.
    pub fn match_hash_only(&self, file_name: &str, md5: &[u8], size: i64) -> Result<String> {
        let api_path = "/api/v2/match";
        let response = self.client
            .post(format!("{}{api_path}", self.api_base))
            .headers(self.signed_headers(api_path)?)
            .json(&serde_json::json!({
                "fileName": file_name,
                "fileHash": hex::encode(md5),
                "fileSize": size,
                "videoDuration": 0,
                "matchMode": "hashOnly",
            }))
            .send()
            .context("请求 Dandanplay 文件匹配 API 失败")?;
        Self::check_response(response, api_path)
    }

    /// 按 API 路径和当前时间生成请求签名头.
    fn signed_headers(&self, api_path: &str) -> Result<HeaderMap> {
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .context("系统时间早于 Unix epoch")?
            .as_secs() as i64;
        let signature = BASE64.encode(Sha256::digest(
            format!("{}{}{}{}", self.appid, timestamp, api_path, self.appsecret).as_bytes(),
        ));
        let mut headers = HeaderMap::new();
        headers.insert(ACCEPT, HeaderValue::from_static("application/json"));
        headers.insert(USER_AGENT, HeaderValue::from_static("anime-tool/0.1"));
        headers.insert(
            "X-AppId",
            HeaderValue::from_str(&self.appid).context("Dandanplay AppID 不能用作 HTTP 请求头")?,
        );
        headers.insert(
            "X-Timestamp",
            HeaderValue::from_str(&timestamp.to_string()).expect("timestamp is valid ASCII"),
        );
        headers.insert(
            "X-Signature",
            HeaderValue::from_str(&signature).expect("signature is valid ASCII"),
        );
        Ok(headers)
    }

    /// 检查 HTTP 状态并读取响应正文.
    fn check_response(response: Response, api_path: &str) -> Result<String> {
        let status = response.status();
        let body = response.text().context("读取 Dandanplay 响应失败")?;
        if !status.is_success() && status != StatusCode::FOUND {
            let message = serde_json::from_str::<serde_json::Value>(&body)
                .ok()
                .and_then(|value| value.get("errorMessage")
                    .and_then(serde_json::Value::as_str)
                    .map(ToOwned::to_owned))
                .unwrap_or_else(|| body.trim().to_owned());
            bail!(
                "Dandanplay API 请求失败: {} {}: {}",
                status,
                api_path,
                if message.is_empty() { "无错误信息" } else { &message }
            );
        }
        Ok(body)
    }
}
