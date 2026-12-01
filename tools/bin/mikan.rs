
// tools/bin/mikan.rs
// 从 public.view_ids 读取蜜柑 RSS ID, 获取订阅内容并更新订阅和种子信息.

use anyhow::{Context, Result};
use clap::Parser;
use reqwest::blocking::Client as HttpClient;

use anime_tool::{kg::utils, mikan::{MikanRssId, mikan_rss_fetch_feeds}};


/// 无位置参数的同步命令, 支持标准帮助和版本选项.
#[derive(Parser)]
#[command(name = "mikan", version, about = "从 public.view_ids 获取蜜柑 RSS 并更新种子信息")]
struct Cli {
    /// 指定要更新的蜜柑 RSS ID, 省略时从数据库读取全部 ID
    id: Option<i32>,
}


/// 执行同步并在整体失败时输出错误链和非零退出码.
fn main() {
    if let Err(error) = run() {
        eprintln!("同步蜜柑 RSS 失败: {error:#}");
        std::process::exit(1);
    }
}

/// 读取订阅 ID, 分批并发获取并逐订阅提交, 单项失败不影响后续项.
fn run() -> Result<()> {

    let cli = Cli::parse();
    let env = utils::EnvConfig::load(false)?;

    let config = env.mikan()?;
    let mut db = env.connect_configured()?;

    // 指定了 ID 时直接使用, 否则读取去重后的订阅 ID
    let ids: Vec<i32> = match cli.id {
        Some(id) => vec![id],
        None => db.query(include_str!("../sql/mikan/select_ids.sql"), &[]).context("读取 public.view_ids.mikan_rss_id 失败")?
            .into_iter().map(|row| row.try_get(0)).collect::<std::result::Result<_, _>>()?,
    };
    if ids.is_empty() {
        println!("view_ids 中没有 mikan_rss_id, 无需同步");
        return Ok(());
    }
    let ids = ids.into_iter().map(|id| {
        MikanRssId::try_from(id).with_context(|| format!("mikan_rss_id 不能小于 0: {id}"))
    }).collect::<Result<Vec<_>>>()?;

    let client = HttpClient::builder()
    .user_agent(concat!("anime-tool/", env!("CARGO_PKG_VERSION"), " Mikan-RSS"))
    .timeout(config.timeout)
    .build().context("创建 HTTP 客户端失败")?;

    // 在请求前准备语句, 尽早发现表结构问题, 并复用服务器端执行计划.
    let rss_stmt = db.prepare(include_str!("../sql/mikan/upsert_rss.sql"))
        .context("准备 mikan_rss 更新语句失败")?;
    let torrent_stmt = db.prepare(include_str!("../sql/mikan/upsert_torrent.sql"))
        .context("准备 mikan_torrent 更新语句失败")?;
    // 设置进度条
    let progress = utils::progress_bar(ids.len() * 2, utils::SYNC_PROGRESS_TEMPLATE, None)?;

    // 批量获取种子
    let feeds = mikan_rss_fetch_feeds(&client, &config.rss_base, &ids, Some(&progress))
    .context("抓取蜜柑 RSS 失败")?;
    let len = feeds.len();

    // 写入数据库
    let mut rss_affected = 0u64;
    let mut tor_affected = 0u64;
    for feed in feeds {

        let id = match i32::try_from(feed.id) {
            Ok(id) => id,
            Err(e) => {
                eprintln!("mikan_rss_id 超出 PostgreSQL integer 范围: {e}");
                continue;
            },
        };

        let mut tx = match db.transaction() {
            Ok(tx) => tx,
            Err(e) => { eprintln!("开始更新事务失败: {e}"); continue }
        };
        rss_affected += match tx.execute(&rss_stmt, &[&id, &feed.title]) {
            Ok(affected) => affected,
            Err(e) => { eprintln!("更新 mikan_rss 失败: {e}"); continue }
        };
        for torrent in &feed.torrents {
            tor_affected += match tx.execute(&torrent_stmt,
            &[
                &torrent.hash_v1.as_slice(),
                &id,
                &torrent.file_byte_count,
                &torrent.title,
                &torrent.description,
                &torrent.pub_datetime,
            ]) {
                Ok(affected) => affected,
                Err(e) => { eprintln!("更新 mikan_torrent 失败: {e}"); continue; }
            };
        }
        match tx.commit() {
            Ok(_) => (),
            Err(e) => { eprintln!("提交事务失败: {e}"); continue }
        }
    }

    progress.finish_with_message("蜜柑 RSS 处理完成");
    println!("成功订阅: {len}, 插入更新 RSS 条目: {rss_affected}, 插入更新种子条目: {tor_affected}");
    Ok(())
}
