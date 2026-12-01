# media_watch 数据库契约

`media_watch` 使用 `PG_HOST`, `PG_PORT`, `PG_USER`, `PG_PASSWORD` 和 `PG_DB`
连接 PostgreSQL. 所有媒体查询都限制在 `MEDIA_FOLDER_ID` 对应的目录.
服务启动时通过只读查询检查必需的表和列.

## 使用的数据表

| 表 | 用途 |
| --- | --- |
| `public.path` | 指定目录中的逻辑路径和文件大小. |
| `public.path_file` | 将 `(folder_id, related_path)` 映射到内容 SHA-256. |
| `public.media_file` | 保存 SHA-256, 文件大小, Dandanplay 剧集 ID 和播放配置. |
| `public.dandanplay_danmaku` | 保存按剧集 ID 关联的弹幕. |
| `public.dandanplay_episode` | 提供剧集序号和标题. |
| `public.dandanplay_anime` | 提供动画标题. |

`media_file.file_sha256` 为 32 字节 SHA-256, API 使用 64 位小写十六进制字符串.
媒体索引会更新 `pre16mib_md5`, `file_size` 和 `file_sha256`.
播放配置包含观看位置和视频/音频/字幕流索引.
`ddp_epi_id` 可为空, 正整数或 `-1`; 多个路径指向同一 SHA-256 时共享该关联.

数据库路径相对于配置目录, 对外媒体地址为 `/media/<related_path>`.
服务拒绝 `/media` 外路径, 空路径段, `.`/`..`, 反斜线和 NUL 字节.
读取媒体前会检查规范化路径和文件大小.

## SQL 与参数

服务查询集中在 `servers/media_watch/backend/sql/`, 通过 `include_str!`
编译期嵌入. 运行时无需单独部署这些 SQL 文件.
参数值通过 SQLx 绑定, 结果由后端代码转换为 API 数据结构.

| 操作 | 数据库操作 | 入口 |
| --- | --- | --- |
| 校验媒体, 弹幕和番剧表结构 | `SELECT` | 服务启动 |
| 查询指定目录的媒体和播放配置 | `SELECT` | `GET /api/media` |
| 按 SHA-256 查找媒体路径 | `SELECT` | 媒体详情和缓存操作 |
| 保存播放位置及流索引 | `UPDATE` | `PUT /api/media/configs` |
| 设置或识别剧集 ID | `SELECT`, `UPDATE` | episode 和 identify API |
| 读取弹幕 | `SELECT` | `GET /api/danmaku/{episode_id}` |
| 同步弹幕 | `SELECT`, `INSERT`, `UPDATE` | 弹幕 refresh API |
| 同步已扫描路径和内容哈希 | `INSERT`, `UPDATE`, `DELETE` | 索引任务 |
| 刷新番剧和剧集元数据 | `SELECT`, `INSERT`, `UPDATE` | anime refresh API |

播放配置更新只修改 `watch_position`, `video_stream_index`,
`audio_stream_index` 和 `subtitle_stream_index`.
它不改动剧集关联, 索引哈希和文件大小.

索引任务对 `path` 插入或更新已扫描的路径字段, 并仅删除所选目录中已不存在的路径.
它对 `path_file` 写入路径与 SHA-256, 对 `media_file` 写入内容哈希和大小.
已存在的剧集关联, 位置和流配置由 upsert 保留.
路径同步和哈希保存分属不同事务; 取消或事务失败时未提交内容回滚.

## 弹幕和番剧元数据

弹幕按 `(ddp_epi_id, cid)` 保存. 该表不要求对应剧集行存在,
同步不会先查询 `dandanplay_episode`. 在线刷新需先验证剧集 ID 与当前配置目录中的
媒体关联, 这是接口授权检查, 不代表必须存在本地番剧元数据.
获取和解析完整响应后, 服务在一个事务中 upsert `ddp_epi_id`, `cid`,
出现时间, 模式, 颜色, 用户 ID, 正文, 原始参数和更新时间.
同一响应中的重复 `cid` 只保留首次出现的记录. 参数字段分别解析; 无法解析的时间
保存为 `NULL`, 模式和颜色使用默认值. 任一记录写入失败时整个事务回滚.
API 响应中未包含的弹幕记录不会删除. 在线写入要求 `INSERT` 和 `UPDATE` 权限.

数据库读取使用 `anime-tool-library` 的 `DanmakuComment` 模型和 `load_danmaku`
函数, SQL 位于 `library/sql/ddp/select_danmaku.sql`. 加载时过滤缺少出现时间的记录,
验证时间, 模式和颜色, 并按出现时间及 `cid` 稳定排序.

设置剧集 ID 只更新 `media_file.ddp_epi_id`.
在线识别会检查请求路径仍属于授权的内容, 且关联没有并发变化.
识别操作不写入本地番剧或剧集元数据.

番剧信息刷新读取已保存的 `ddp_epi_id`, 从本地剧集记录获取 `ddp_ani_id`;
本地记录缺失时按 `ddp_epi_id / 10000` 推导动画 ID.
服务获取完整番剧包并核验动画 ID 和目标剧集后, 在一个事务中 upsert 动画及返回的剧集.
API 未返回的剧集记录保留. 刷新不会修改媒体关联, 播放配置或弹幕.

## 权限边界

运行账号按需需要数据库 `CONNECT` 和 schema `USAGE`, 并需读取上述表.

- 播放设置需要更新 `media_file` 的四个播放配置列.
- 剧集关联和识别需要更新 `media_file.ddp_epi_id`.
- 网页索引需要对 `path`, `path_file` 和 `media_file` 执行对应的插入, 更新和删除.
- 弹幕刷新需要对 `dandanplay_danmaku` 插入和更新.
- 番剧刷新需要对 `dandanplay_anime` 和 `dandanplay_episode` 插入和更新.

服务使用的查询和写入边界详见[部署指南的数据库权限](../service-deployment.md#数据库权限).
服务只执行应用查询和上述明确范围的写操作, 不执行 DDL, `COPY`, 授权或维护命令.
