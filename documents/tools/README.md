# Anime Tool

用于动画数据同步, 媒体索引, Dandanplay 弹幕处理以及 Markdown / JSON 数据处理的工具集.

## 文档

- [文档索引](docs/README.md) 和 [全部命令](docs/bin-programs.md)
- [环境变量配置](../environment.md)
- 路径扫描: [path](docs/bin/path.md)
- 媒体索引: [media](docs/bin/media.md)
- qBittorrent 同步: [qb](docs/bin/qb.md)
- [逻辑路径数据库架构](docs/database-path-migration.md)
- [弹幕播放与渲染](docs/danmaku.md), [ODS 导入](docs/ods2pg.md), [Markdown 和 JSON 工具](docs/md-tools.md)
- [服务构建与部署](../service-deployment.md)
- [view_watch 页面使用](../view_watch.md)

通过 Cargo 运行命令:

```text
cargo run --bin <命令> -- <参数>
```

数据库和 API 凭据等配置请参考各命令文档. 不要将实际凭据提交到仓库.
