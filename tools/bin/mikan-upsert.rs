
// tools/bin/mikan-upsert.rs
// 按 RSS ID 插入蜜柑订阅, 并可选更新关联的 Bangumi 动画 ID.

use anyhow::{Context, Result};
use anime_tool::kg::utils::EnvConfig;
use clap::Parser;

/// 蜜柑订阅插入或更新命令的参数.
#[derive(Parser)]
#[command(name = "mikan-upsert", version, about = "插入或更新蜜柑 RSS 订阅")]
struct Cli {
    /// 非负的蜜柑 RSS 订阅 ID.
    #[arg(value_parser = clap::value_parser!(i32).range(0..))]
    mikan_rss_id: i32,
    /// 可选的非负 Bangumi 动画 ID, 省略时保留已有的关联.
    #[arg(value_parser = clap::value_parser!(i32).range(0..))]
    bgm_ani_id: Option<i32>,
}

/// 执行命令并在失败时报告完整错误链.
fn main() {
    if let Err(error) = run() {
        eprintln!("更新蜜柑 RSS 失败: {error:#}");
        std::process::exit(1);
    }
}

/// 读取参数和数据库配置, 按 RSS ID 写入订阅.
fn run() -> Result<()> {
    let cli = Cli::parse();
    let env = EnvConfig::load(false)?;
    let mut db = env.connect_configured()?;
    let affected = db.execute(
        include_str!("../sql/mikan/upsert_rss_id.sql"),
        &[&cli.mikan_rss_id, &cli.bgm_ani_id],
    ).context("插入或更新 mikan_rss 失败")?;
    println!("蜜柑 RSS {} 写入完成, 影响 {affected} 行", cli.mikan_rss_id);
    Ok(())
}
