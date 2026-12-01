
// servers/media_watch/backend/src/main.rs
// 启动 PostgreSQL 播放服务并提供同源 HTTP 服务.

use std::net::SocketAddr;

use anyhow::Result;
use axum::{routing::get, Json};
use tokio::{net::TcpListener, signal::unix::SignalKind};
use tower_http::{services::ServeDir, trace::TraceLayer};
use tracing::info;

mod api;
mod cache;
mod config;
mod constants;
mod db;
mod models;
mod media_index;
mod process;
mod services;
mod utils;

#[cfg(test)]
#[path = "../tests/fixtures/runtime.rs"]
mod testing;

/// 初始化 PostgreSQL 播放服务, 并在 HTTP 停止后回收缓存和连接池.
#[tokio::main]
async fn main() -> Result<()> {
    if std::env::args().any(|arg| arg == "--healthcheck") { return utils::http_check(); }
    tracing_subscriber::fmt().with_env_filter("anime_server=info,tower_http=info").init();
    services::initialize().await?;
    let app = api::router()
        .route("/health", get(health))
        .fallback_service(ServeDir::new("/app/web").append_index_html_on_directories(true))
        .layer(TraceLayer::new_for_http());
    let addr: SocketAddr = "0.0.0.0:8080".parse()?;
    let listener = TcpListener::bind(addr).await?;
    info!("Anime Server listening on http://{addr}");
    let server = axum::serve(listener, app).with_graceful_shutdown(shutdown_signal()).await;
    // 先等待 HTTP 完全停止, 避免清理缓存时仍有请求创建新的写入任务.
    let media_index = services::media_index().shutdown().await;
    let caches = services::cache().shutdown().await;
    services::database().shutdown().await;
    server?;
    media_index?;
    caches?;
    info!("Anime Server exited gracefully");
    Ok(())
}

/// 返回不重新初始化任何管理器的健康状态.
async fn health() -> Json<serde_json::Value> {
    Json(serde_json::json!({"status": "ok"}))
}

/// 将 SIGTERM 或 Ctrl+C 转为 Axum 的停止接收信号.
async fn shutdown_signal() {
    let mut terminate = tokio::signal::unix::signal(SignalKind::terminate()).expect("cannot install SIGTERM handler");
    tokio::select! {
        result = tokio::signal::ctrl_c() => {
            if let Err(error) = result { tracing::error!("signal handler failed: {error}"); }
        },
        _ = terminate.recv() => {},
    }
}
