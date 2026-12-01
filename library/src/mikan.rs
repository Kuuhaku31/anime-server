
// library/src/mikan.rs
// 提供蜜柑 RSS 请求解析和频道及种子信息的共享数据模型.

use std::{collections::HashSet, thread, time::Duration};

use anyhow::{Context, Result, bail};
use chrono::{DateTime, FixedOffset, NaiveDateTime, TimeZone, Utc};
use indicatif::ProgressBar;
use reqwest::blocking::Client as HttpClient;
use roxmltree::{Document, Node};
use url::Url;

use crate::utils::Sha1Data;

/// 蜜柑 RSS 订阅的非负整数 ID.
pub type MikanRssId = u32;

/// 批量抓取蜜柑 RSS 时同时执行的最大请求数.
pub const MIKAN_RSS_FETCH_CONCURRENCY: usize = 4;

/// 蜜柑 RSS 扩展节点使用的命名空间, 不随请求域名改变.
const TORRENT_NS: &str = "https://mikanani.me/0.1/";

/// 蜜柑请求配置, 数据库使用同项目的 PG_* 环境变量.
pub struct MikanConfig {
    pub rss_base: Url,     // RSS 接口地址.
    pub timeout: Duration, // 单次请求的超时.
    pub delay: Duration,   // 相邻订阅请求之间的等待时间.
}

/// 一次 RSS 请求解析出的频道信息和种子列表.
pub struct MikanRssFeed {
    pub id:       MikanRssId,            // RSS 订阅 ID
    pub title:    Option<String>,        // RSS 频道标题.
    pub torrents: Vec<MikanTorrent>,     // RSS 频道中的种子列表.
}

// 为 MikanRssFeed 实现 PartialEq, Eq 和 Hash, 仅基于 id 字段.
impl PartialEq for MikanRssFeed { fn eq(&self, other: &Self) -> bool { self.id == other.id } }
impl Eq for MikanRssFeed {}
impl std::hash::Hash for MikanRssFeed {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) { self.id.hash(state) }
}

/// 对应 mikan_torrent 表的可写种子信息.
pub struct MikanTorrent {
    pub hash_v1         : Sha1Data,    // 从下载地址或详情页地址提取的 20 字节 v1 hash
    pub file_byte_count : Option<i64>, // torrent/contentLength 或 enclosure/length 中的文件字节数

    pub title        : Option<String>,        // 种子标题
    pub description  : Option<String>,        // RSS 条目描述, 保留解码后的文本内容
    pub pub_datetime : Option<DateTime<Utc>>, // 发布时间, 无时区的原始值按 UTC+8 解释
}

pub type MikanRssFeedSet = HashSet<MikanRssFeed>;


/// 请求指定订阅, 校验 HTTP 状态后解析 RSS, 不下载 torrent 文件.
pub fn mikan_rss_fetch_feed(client: &HttpClient, base: &Url, id: MikanRssId) -> Result<MikanRssFeed> {

    /// 按名称和命名空间查找直接子节点, 不受 XML 前缀名称影响.
    fn child<'a, 'input>(node: Node<'a, 'input>, name: &str, namespace: Option<&str>) -> Option<Node<'a, 'input>> {
        node.children().find(|child| child.is_element()
        && child.tag_name().name() == name && child.tag_name().namespace() == namespace)
    }

    /// 获取直接子节点的首段文本, 解码 XML 实体及 CDATA 并去除首尾空白.
    fn child_text(node: Node<'_, '_>, name: &str, namespace: Option<&str>) -> Option<String> {
        child(node, name, namespace)?.text().map(str::trim)
        .filter(|text| !text.is_empty()).map(str::to_owned)
    }

    /// 沿用旧脚本的字段优先级, 从命名空间扩展节点和 enclosure 解析条目.
    fn parse_item(item: Node<'_, '_>) -> Result<MikanTorrent> {

        /// 按地址优先级寻找恰好 40 位且边界不是十六进制字符的 hash.
        fn extract_hash(urls: &[Option<&str>]) -> Option<[u8; 20]> {
            for url in urls.iter().flatten() {
                for token in url.split(|ch: char| !ch.is_ascii_hexdigit()).filter(|token| token.len() == 40) {
                    let mut hash = [0u8; 20];
                    if hex::decode_to_slice(token, &mut hash).is_ok() { return Some(hash); }
                }
            }
            None
        }

        /// 解析带时区日期, 无时区的蜜柑日期按用户指定的 UTC+8 解释
        fn parse_datetime(value: &str) -> Result<DateTime<Utc>> {
            if let Ok(date) = DateTime::parse_from_rfc3339(value) {
                return Ok(date.with_timezone(&Utc));
            }
            if let Ok(date) = DateTime::parse_from_rfc2822(value) {
                return Ok(date.with_timezone(&Utc));
            }
            let naive = NaiveDateTime::parse_from_str(value, "%Y-%m-%dT%H:%M:%S%.f")
                .with_context(|| format!("无法解析发布时间: {value:?}"))?;
            let offset = FixedOffset::east_opt(8 * 60 * 60).context("创建 UTC+8 时区失败")?;
            let date = offset.from_local_datetime(&naive).single().context("转换发布时间失败")?;
            Ok(date.with_timezone(&Utc))
        }

        let torrent = child(item, "torrent", Some(TORRENT_NS)).context("缺少 torrent 节点")?;
        let enclosure = child(item, "enclosure", None).context("缺少 enclosure 节点")?;
        let torrent_url = enclosure.attribute("url").filter(|url| !url.is_empty())
        .context("缺少 enclosure.url")?;

        let page_url = child_text(item, "link", None);
        let torrent_page_url = child_text(torrent, "link", Some(TORRENT_NS));
        let hash_v1 = extract_hash(&[Some(torrent_url), page_url.as_deref(), torrent_page_url.as_deref()])
        .context("无法从下载地址或详情页提取 40 位种子 hash")?;

        let size = child_text(torrent, "contentLength", Some(TORRENT_NS));
        let file_byte_count = size.as_deref().or_else(|| enclosure.attribute("length"))
        .map(|value| value.parse::<i64>().context("种子大小不是有效的 bigint"))
        .transpose()?;

        let pub_datetime = child_text(torrent, "pubDate", Some(TORRENT_NS))
        .map(|value| parse_datetime(&value)).transpose()?;

        Ok(MikanTorrent {
            hash_v1,
            file_byte_count,
            title: child_text(item, "title", None),
            description: child_text(item, "description", None),
            pub_datetime,
        })
    }

    let mut url = base.clone();
    // 覆盖已有 bangumiId, 同时保留反向代理可能需要的其他查询参数.
    let pairs: Vec<_> = url.query_pairs().filter(|(key, _)| key != "bangumiId")
        .map(|(key, value)| (key.into_owned(), value.into_owned())).collect();
    url.set_query(None);
    url.query_pairs_mut().extend_pairs(pairs).append_pair("bangumiId", &id.to_string());
    let xml = client.get(url).send().context("获取 RSS 失败")?
        .error_for_status().context("RSS 返回错误 HTTP 状态")?
        .text().context("读取 RSS 响应失败")?;
    {
        let xml: &str = &xml;
        let document = Document::parse(xml.trim_start_matches('\u{feff}')).context("解析 RSS XML 失败")?;
        let root = document.root_element();
        if !root.has_tag_name("rss") {
            bail!("响应根节点不是 rss");
        }
        let channel = child(root, "channel", None).context("RSS 缺少 channel 节点")?;
        let mut torrents = Vec::new();
        for (index, item) in channel.children().filter(|node| node.has_tag_name("item")).enumerate() {
            torrents.push(parse_item(item).with_context(|| format!("解析 item[{}] 失败", index + 1))?);
        }

        // 移除 title 开头 'Mikan Project - ' 前缀
        let title = child_text(channel, "title", None);
        let title = title.as_deref().map(|t| t.strip_prefix("Mikan Project - ").unwrap_or(t).to_string());
        let link = child_text(channel, "link", None).ok_or(anyhow::anyhow!("RSS 缺少 link 节点"))?; // 形如: http://mikanani.me/RSS/Bangumi?bangumiId=xxx
        let url = Url::parse(&link).context("解析 RSS link 失败")?;
        let id = url.query_pairs().find(|(key, _)| key == "bangumiId")
        .map(|(_, value)| value.parse::<MikanRssId>().context("解析 bangumiId 失败"))
        .transpose()?
        .ok_or(anyhow::anyhow!("RSS link 中缺少 bangumiId"))?;

        Ok(MikanRssFeed { id, title, torrents })
    }
}


/// 有界并发抓取订阅并返回按订阅 ID 去重的成功结果, 每项完成后推进可选进度条.
/// 单项请求或解析失败记录错误并跳过, 工作线程异常则返回整体错误.
pub fn mikan_rss_fetch_feeds(
    client: &HttpClient,
    base: &Url,
    ids: &[MikanRssId],
    process_bar: Option<&ProgressBar>,
) -> Result<MikanRssFeedSet>
{
    let mut feeds = HashSet::with_capacity(ids.len());
    for batch in ids.chunks(MIKAN_RSS_FETCH_CONCURRENCY) {

        let results = thread::scope(|scope| {
            let workers: Vec<_> = batch.iter().map(|&id| {
                scope.spawn(move || {
                    let result = mikan_rss_fetch_feed(client, base, id)
                    .with_context(|| format!("获取蜜柑 RSS {id} 失败"));

                    if let Some(progress) = process_bar { progress.inc(1) } // 更新进度条

                    result
                })
            }).collect();

            // 全部线程均完成回收后再传播异常, 避免未回收线程的 panic 逃逸.
            let results: Vec<_> = workers.into_iter().map(|worker| {
                worker.join().map_err(|_| anyhow::anyhow!("蜜柑 RSS 抓取线程异常退出"))
            }).collect();
            results.into_iter().collect::<Result<Vec<_>>>()
        }).with_context(|| format!("抓取蜜柑 RSS 批次失败"))?;

        // 将本批次抓取到的 RSS feed 插入到总集合中
        for r in results {
            match r {
                Ok(f) => feeds.insert(f),
                Err(e) => {
                    eprintln!("解析 RSS feed 失败: {:?}", e);
                    continue
                }
            };
        }
    }
    Ok(feeds)
}