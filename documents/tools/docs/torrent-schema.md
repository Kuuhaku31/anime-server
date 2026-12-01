# Torrent 数据库表结构

本文描述 `main` 库路径架构中的 Torrent 表. 完整 Path, Media File, 领域表和迁移说明见 [逻辑路径数据库架构](database-path-migration.md).

## `public.torrent`

| 字段 | PostgreSQL 类型 | 允许 NULL | 说明 |
| --- | --- | --- | --- |
| `torrent_hash_v1` | `bytea` | 否 | 20 字节 v1 info hash, 主键 |
| `contents` | `bytea` | 否 | 原始 `.torrent` 文件内容, 不得为空 |
| `title` | `text` | 是 | qBittorrent 显示的种子名称 |
| `category` | `text` | 是 | qBittorrent 分类 |

`torrent_hash_v1` 有 20 字节长度检查, `contents` 有非空检查.

## `public.torrent_file`

| 字段 | PostgreSQL 类型 | 允许 NULL | 说明 |
| --- | --- | --- | --- |
| `torrent_hash_v1` | `bytea` | 否 | 引用 `torrent.torrent_hash_v1` |
| `relative_path` | `text` | 否 | Torrent 内部文件地址, 使用正斜杠 |
| `file_size` | `bigint` | 是 | qBittorrent 提供的字节数, 不得为负 |
| `file_sha256` | `bytea` | 是 | 32 字节文件哈希, 不设外键 |

联合主键为 `(torrent_hash_v1, relative_path)`. 文件哈希可空且建立普通索引, 便于按内容查询.

## 关系和写入行为

- 一条 Torrent 可以关联多条 Torrent File 记录.
- 删除 Torrent 时, 其 Torrent File 记录级联删除.
- `in_qb.torrent_hash_v1` 记录当前 qBittorrent 快照, 不设外键.
- `qb` 每次刷新同一 Torrent 的文件列表和文件大小, 删除不再存在的文件记录, 并保留已有 SHA-256.
- Torrent File 和 Path File 的哈希冲突时, Path File 为权威值.
- 绝对路径不保存在这两张表中. Torrent File 地址只表示 Torrent 内部相对路径.

此结构由 `database/migrations/20261130_path_based_storage.sql` 建立. 不要对已经迁移的数据库直接执行该脚本.
