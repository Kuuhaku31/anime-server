# 命令速查

本文按用途列出 `tools/bin/` 中的命令及说明入口. 从仓库根目录运行:

```sh
cargo run --bin <命令> -- <参数>
```

使用 `-h` 或 `--help` 查看命令参数. 环境变量和默认值见
[环境变量参考](../environment.md).

## 数据库和目录操作

| 命令 | 功能 |
| --- | --- |
| [`path`](bin/path.md) | 扫描指定目录并同步逻辑路径. |
| [`media`](bin/media.md) | 为已索引媒体计算并保存哈希. |
| [`qb`](bin/qb.md) | 同步 qBittorrent 种子快照和文件信息. |
| `set-ids` | 按文本顺序替换 PostgreSQL `public.ids`, 从 1 重新编号并保留重复 ID. |
| `set-db-ids` | 从文本文件重建 SQLite `ids` 表. |
| `scan-files` | 递归扫描目录并重建 SQLite `file` 表. |
| `ods2pg` | 按列映射或 ODS 配置块 upsert PostgreSQL 表. 详见 [ODS 导入](ods2pg.md). |

`path`, `media`, `qb`, `set-ids`, `set-db-ids` 和 `scan-files` 会写入数据库.
运行前核对数据库位置, 输入路径和所选 folder ID.
所有 PostgreSQL 工具使用 `PG_DB`; `ods2pg` 可使用命令行连接参数覆盖环境设置.

`set-ids <输入文件>` 只读取一列正整数 `bgm_ani_id`. 每次覆盖会清空旧列表并重置
`index` identity, 失败时数据和编号一起回滚. 空文件会清空列表.
表结构, 顺序和关联视图规则见 [ID 列表与关联视图](ids-schema.md).

## Bangumi 和 Dandanplay

| 命令 | 功能 |
| --- | --- |
| `bgm` | 同步指定动画或 `public.ids` 中的 Bangumi 动画和剧集到 PostgreSQL. |
| `bgm-pkg` | 获取 Bangumi 数据包并写入 SQLite; `set-id` 子命令管理待处理 ID. |
| `ddp` | 批量同步 Dandanplay 动画和剧集. |
| `ddp-pkg` | 同步指定 Dandanplay 动画和剧集. |
| `ddp-anime` | 获取并缓存 Dandanplay 动画 JSON. |
| `ddp-danmaku` | 获取并缓存 Dandanplay 弹幕 JSON. |
| `ddp-danmaku-fetch-json` | 获取指定剧集的原始弹幕 JSON 并保存到指定文件. |
| `ddp-danmaku-db` | 获取单集弹幕并写入 PostgreSQL. |
| `ddp-match` | 按文件大小和前缀哈希请求 Dandanplay 匹配. |
| `media-identify` | 对数据库中尚未识别的媒体执行 Dandanplay 哈希匹配. |
| `render-ass` | 将缓存弹幕 JSON 渲染为 ASS 字幕. |

Dandanplay 参数优先级, 缓存结构和配置文件见
[Dandanplay 缓存与渲染](danmaku.md). `render-ass` 只读取缓存,
不调用 Dandanplay API.

`bgm <bgm-ani-id>` 同步指定动画及其剧集; 不指定 ID 时同步 `public.ids`.

## 订阅, 播放和媒体处理

| 命令 | 功能 |
| --- | --- |
| `mikan` | 同步 Mikan RSS 订阅及种子信息. |
| `mikan-upsert` | 按 RSS ID 插入订阅, 可选设置 Bangumi 动画 ID. |
| [`kg-play`](kg-play.md) | 使用 MPV 播放媒体并显示数据库弹幕. |
| `ani-prepare` | 复制媒体并从字幕轨提取 ASS, 生成 `ani.json`. |
| `merge-ass` | 合并 ASS 字幕和弹幕文件. |

`mikan-upsert <mikan-rss-id> [bgm_ani_id]` 使用 PostgreSQL 连接配置.
省略动画 ID 时, 已有订阅保留原关联, 新订阅的关联为 NULL.
已有订阅的标题和同步时间不变.

`view_ids` 每个列表 index 只展示最小的关联 Dandanplay 和 Mikan ID.
不指定 ID 的 `mikan` 与 `ddp` 批量同步只读取这些代表记录, 不展开其余关联.

## Markdown 和 JSON

| 命令 | 功能 |
| --- | --- |
| `json_get` | 按 JSON 路径读取文件中的数据. |
| `md_update` | 按 Markdown `meta` 区域更新 JSON fenced block. |
| `md2table` | 将 Markdown 标题和 `meta` 转换为表格或 SQLite 数据. |

用法见[Markdown 和 JSON 工具](md-tools.md).

## 配置约定

多数 Rust 工具从当前工作目录读取 `.env`, 进程环境变量优先.
不同命令仅校验自身使用的配置. 数据库连接使用 PostgreSQL 驱动 `NoTls`.
Dandanplay 凭据,缓存目录, API 地址和 qBittorrent 连接参数见
[环境变量参考](../environment.md).

## SQL 文件

工具 SQL 位于 `tools/sql/`, 共享 SQL 位于 `library/sql/`.
Rust 在编译时嵌入查询. 命令运行不需要单独安装或挂载 SQL 文件.
