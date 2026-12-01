# 命令行工具

`tools/` 提供媒体索引, 动画元数据同步, 弹幕处理和通用数据转换命令.
工具依赖 `anime-tool-library` 共享库, 配置环境变量和数据目录见
[环境变量参考](../environment.md).

从仓库根目录运行命令:

```sh
cargo run --bin <命令> -- <参数>
```

完整命令列表见[命令速查](docs/bin-programs.md).
path, media 和 qb 的详细用法分别见[path](docs/bin/path.md),
[media](docs/bin/media.md) 和[qb](docs/bin/qb.md); 数据库字段见下方数据表文档.
运行会修改数据库的命令前, 先核对当前 `.env` 和 `PG_DB`.

## 数据库和 SQL

工具专用 SQL 位于 `tools/sql/`, 共享库 SQL 位于 `library/sql/`,
media_watch 服务 SQL 位于 `servers/media_watch/backend/sql/`.
Rust 在编译时嵌入 SQL, 运行时无需单独部署这些文件.
查询参数仍通过数据库驱动绑定.

- [路径与媒体索引](docs/database-path.md)
- [Bangumi 数据表](docs/bangumi-schema.md)
- [Dandanplay 数据表](docs/dandanplay-schema.md)
- [Torrent 数据表](docs/torrent-schema.md)

## 工具说明

- [Dandanplay 缓存和 ASS 渲染](docs/danmaku.md)
- [kg-play 弹幕播放](docs/kg-play.md)
- [Markdown 和 JSON 工具](docs/md-tools.md)
- [ODS 导入 PostgreSQL](docs/ods2pg.md)
- [部署和服务配置](../service-deployment.md)
