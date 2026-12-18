# 路径和媒体数据库

本文说明 `path`, `path_file`, `media_file` 和 qBittorrent 表之间的当前关系,
以及 `path`, `media` 和 `qb` 命令的职责.

## 地址模型

数据库不保存本机绝对路径. 文件位置由 `folder_id` 和 `related_path` 表示:
前者选择已配置的根目录, 后者是使用 `/` 分隔的相对路径.
相对路径不得以 `/` 开头或结尾, 不得包含反斜线, 空路径段, `.` 或 `..`.

`FOLDER_IDS` 将稳定的 folder ID 映射到工具运行主机的绝对目录:

```env
FOLDER_IDS='{"qb":"D:\\qb\\downloads","archive":"/mnt/archive/anime"}'
```

ID 长度为 1 到 64 个 ASCII 字母, 数字, `_` 或 `-`.
根目录必须为绝对路径. Linux/WSL 环境中 Windows 盘符路径使用 `/mnt/<drive>/...`.
服务的 `/media` 挂载与 folder ID 配置见[环境变量](../environment.md).

## 核心表

### `public.path`

保存 `folder_id`, `related_path`, `file_size`, `edited_time`, `created_time`
和 `update_time`. 主键为 `(folder_id, related_path)`.
`file_size` 不得为负数; 文件时间在可用时记录.

### `public.path_file`

主键同样为 `(folder_id, related_path)`, 并保存 32 字节 `file_sha256`.
对 `path` 的外键级联删除对应记录.
该表是逻辑路径到内容哈希的映射来源.

### `public.media_file`

按 `file_sha256` 保存内容级信息, 包括前 16 MiB MD5, 文件大小,
Dandanplay 剧集 ID, 播放位置和视频/音频/字幕流选择.
`ddp_epi_id` 可为空, 为正值或使用 `-1` 表示未精确匹配.
路径索引不会覆盖已有剧集关联和播放配置.

### Torrent 表

- `public.torrent` 以 20 字节 v1 info hash 为主键, 保存 torrent 原始内容,
  标题和分类.
- `public.torrent_file` 以 torrent hash 和 torrent 内相对路径为联合主键,
  保存文件大小及可空的 32 字节 SHA-256.
- `public.in_qb` 保存 qBittorrent 当前快照中的种子 hash.

Torrent 文件哈希与逻辑路径哈希均不使用内容外键.
`torrent_file` 的绝对本机路径不写入数据库.

## 视图

- `public.view_path_file` 提供逻辑路径, 文件名, 扩展名, 时间和内容哈希等字段.
- `public.view_media_file` 关联媒体与逻辑路径, Torrent, Mikan 和 Dandanplay 数据.
- `public.view_watch` 提供文件和种子页面所需的数据.
- `public.view_watch_episode` 提供观看剧集页面所需的数据.
- `public.view_ids` 按 `ids.index` 提供动画 ID, 代表关联及独立计数, 字段顺序见
  [ID 列表与关联视图](ids-schema.md).

`view_watch` 使用 folder ID 和逻辑相对路径标识文件.
`view_watch_episode` 包含动画与剧集信息, 观看状态, 评分, 放送日期,
ISO 星期和蜜柑订阅标题. 页面契约见
[view_watch 页面说明](../view_watch/README.md).

## 命令职责

- [`path`](bin/path.md) 扫描指定根目录, 写入或更新 `path`, 并清理该目录中已不存在的路径.
- [`media`](bin/media.md) 读取已索引路径, 计算缺失的媒体哈希并更新 `path_file` 和 `media_file`.
- [`qb`](bin/qb.md) 同步 qBittorrent 种子快照, 文件列表和可用哈希.

qBittorrent 返回的绝对路径只在进程中用于映射 `folder_id` 和 `related_path`.

## SQL 文件

工具 SQL 位于 `tools/sql/`, 共享库 SQL 位于 `library/sql/`.
工具和共享库在编译时嵌入查询, 运行时通过参数绑定传递数据值.
