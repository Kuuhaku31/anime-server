# media_watch 开发与测试

本页说明 media_watch 后端和前端的本地构建与测试.
完整容器部署见[服务部署指南](../service-deployment.md).

## Rust 工作区

从仓库根目录构建或运行测试:

```sh
cargo check --workspace --all-targets --locked --offline
cargo test --workspace --locked --offline
```

后端测试覆盖配置, API, 数据库访问, 媒体处理和缓存生命周期.
测试使用本地临时媒体. 需要 PostgreSQL 的验证必须连接一次性数据库,
不要对生产数据库运行写入测试.

## 前端

播放器前端位于 `servers/media_watch/frontend/`:

```sh
cd servers/media_watch/frontend
npm ci --ignore-scripts --no-audit --no-fund
npm test
npm run build
```

本地开发时, 服务端 API 地址和媒体挂载需按本地环境提供.
浏览器的弹幕外观和布局偏好保存在本地浏览器存储中.

## 容器构建

从仓库根目录运行:

```sh
docker compose build media-watch
```

Rust 容器构建阶段复制 `library/`, `tools/bin/`, `tools/sql/` 和后端源码,
再编译 `anime-server`. 前端构建产物与服务二进制一起放入运行镜像.
