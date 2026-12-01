# Torrent 数据表

本文说明 PostgreSQL 中 Torrent 和 qBittorrent 快照的当前数据结构.
逻辑路径及媒体哈希的关系见[路径和媒体数据库](database-path.md).

## `public.torrent`

| 字段 | PostgreSQL 类型 | 可空 | 说明 |
| --- | --- | --- | --- |
| `torrent_hash_v1` | `bytea` | 否 | 20 字节 v1 info hash, 主键. |
| `contents` | `bytea` | 否 | 非空的原始 `.torrent` 文件内容. |
| `title` | `text` | 是 | qBittorrent 种子名称. |
| `category` | `text` | 是 | qBittorrent 分类. |

hash 长度必须为 20 字节, `contents` 不得为空.

## `public.torrent_file`

| 字段 | PostgreSQL 类型 | 可空 | 说明 |
| --- | --- | --- | --- |
| `torrent_hash_v1` | `bytea` | 否 | 引用 `torrent.torrent_hash_v1`. |
| `relative_path` | `text` | 否 | torrent 内部文件路径, 使用 `/`. |
| `file_size` | `bigint` | 是 | 字节数, 不得为负. |
| `file_sha256` | `bytea` | 是 | 32 字节内容哈希, 使用普通索引. |

联合主键为 `(torrent_hash_v1, relative_path)`. 删除 torrent 会级联删除其文件记录.
Torrent 文件哈希可空, 且不引用其他表.

## `public.in_qb`

`in_qb` 保存当前 qBittorrent 快照中的 torrent hash, 不设置外键.
`qb` 命令事务性更新快照, 同步 torrent 和文件记录,
删除已从种子文件列表中消失的路径, 并尽可能关联本地 SHA-256.
逻辑路径和绝对路径的关系见[路径和媒体数据库](database-path.md).
