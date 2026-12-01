# 动画媒体服务

本项目提供本地媒体索引, 浏览器视频播放, 弹幕处理和动画数据管理工具.
服务与命令行工具共享 Rust 库, 使用 PostgreSQL 保存媒体索引和元数据.

## 项目组成

| 路径 | 功能 |
| --- | --- |
| `servers/media_watch/` | 浏览器播放器, Rust API 和 HLS 缓存服务 |
| `servers/view_watch/` | 媒体关联和观看记录管理页面 |
| `tools/` | 媒体索引, 动画元数据, 弹幕和数据处理命令 |
| `library/` | 工具和服务共享的 Rust 功能 |
| `documents/` | 项目配置, 服务行为, 数据库契约和命令说明 |
| `examples/` | Compose 和 `.env` 配置示例 |

## 快速开始

1. 安装 Docker Compose, 并准备好 PostgreSQL 数据库和所需数据表.
2. 复制并填写配置:

   ```sh
   cp examples/.env.example .env
   ```

3. 核对 Compose 配置并启动服务:

   ```sh
   docker compose config --quiet
   docker compose up -d --build
   ```

详细部署条件, 数据库权限和健康检查见[部署指南](documents/service-deployment.md).
全部环境变量见[配置参考](documents/environment.md).

## 文档

从[文档索引](documents/README.md)进入服务, 命令行工具和数据库说明.
不要提交 `.env` 或数据库凭据.
