
// tools/bin/ddp-danmaku-db.rs
// 获取单集 Dandanplay 弹幕并调用共享库写入 PostgreSQL.

use anime_tool::{cli::CommonArgs, kg::{ddp_danmaku, utils}};
use anyhow::{Context, Result, bail};
use clap::Parser;

/// 单集弹幕数据库同步参数.
#[derive(Parser)]
#[command(name = "ddp-danmaku-db", version, about = "同步指定 Dandanplay 剧集的弹幕到 PostgreSQL")]
struct Cli {
    /// Dandanplay 剧集 ID.
    ddp_epi_id: i64,
    /// Dandanplay API 认证和全局配置选项.
    #[command(flatten)]
    common: CommonArgs,
}

/// 同步失败时报告完整错误链并返回非零退出码.
fn main() {
    if let Err(error) = run() {
        eprintln!("同步 Dandanplay 弹幕失败: {error:#}");
        std::process::exit(1);
    }
}

/// 保留命令行配置和缺失剧集行为, 复用共享弹幕同步逻辑.
fn run() -> Result<()> {
    let cli = Cli::parse();
    if cli.ddp_epi_id <= 0 {
        bail!("ddp_epi_id 必须是正的 int64");
    }
    let env = utils::EnvConfig::load(false)?;
    let mut db = env.connect_configured()?;
    let episode_exists: bool = db.query_one(
        "SELECT EXISTS (SELECT 1 FROM public.dandanplay_episode WHERE ddp_epi_id = $1)",
        &[&cli.ddp_epi_id],
    ).context("查询 Dandanplay 剧集是否存在失败")?.get(0);
    if !episode_exists {
        println!("数据库中不存在 Dandanplay 剧集 {}, 结束弹幕同步", cli.ddp_epi_id);
        return Ok(());
    }
    let ddp_config = env.ddp()?;
    let file_config = cli.common.load_config()?;
    let (appid, appsecret) = cli.common.credentials(&file_config)?;
    let client = utils::DdpApiClient::new(appid, appsecret, ddp_config.timeout, &ddp_config.api_base)?;
    let count = ddp_danmaku::sync_episode(&client, &mut db, cli.ddp_epi_id)?;
    println!("剧集 {} 弹幕同步完成, 写入或更新 {count} 条", cli.ddp_epi_id);
    Ok(())
}
