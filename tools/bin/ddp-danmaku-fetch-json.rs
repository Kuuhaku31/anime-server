
// tools/bin/ddp-danmaku-fetch-json.rs
// 获取指定 Dandanplay 剧集的原始弹幕 JSON 并保存到文件.

use std::{fs, path::PathBuf};

use anyhow::{Context, Result, bail};
use anime_tool::{api::DandanplayClient, cli::CommonArgs};
use clap::Parser;

/// 命令行输入的 Dandanplay 剧集 ID 和 JSON 输出文件.
#[derive(Debug, Parser)]
#[command(
    name = "ddp-danmaku-fetch-json",
    version,
    about = "获取指定 Dandanplay 剧集的原始弹幕 JSON 并保存到文件"
)]
struct Cli {
    /// Dandanplay 剧集 ID.
    ddp_epi_id: i64,
    /// 保存 API 原始响应的文件路径.
    output_path: PathBuf,
    /// Dandanplay API 认证和全局配置选项.
    #[command(flatten)]
    common: CommonArgs,
}

/// 报告完整错误链并以非零状态退出.
fn main() {
    if let Err(error) = run() {
        eprintln!("获取 Dandanplay 原始弹幕失败: {error:#}");
        std::process::exit(1);
    }
}

/// 请求指定剧集的弹幕 API 并将未经转换的响应正文写入目标文件.
fn run() -> Result<()> {
    let cli = Cli::parse();
    if cli.ddp_epi_id <= 0 {
        bail!("ddp_epi_id 必须是正整数");
    }

    let config = cli.common.load_config()?;
    let (appid, appsecret) = cli.common.credentials(&config)?;
    let client = DandanplayClient::new(appid, appsecret)?;
    let body = client.danmaku(cli.ddp_epi_id)?;

    if let Some(parent) = cli.output_path.parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)
            .with_context(|| format!("创建输出目录失败: {}", parent.display()))?;
    }
    fs::write(&cli.output_path, body.as_bytes())
        .with_context(|| format!("写入弹幕 JSON 失败: {}", cli.output_path.display()))?;
    println!(
        "剧集 {} 的原始弹幕已保存: {}",
        cli.ddp_epi_id,
        cli.output_path.display()
    );
    Ok(())
}
