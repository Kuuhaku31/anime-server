# qb

`qb` 从 qBittorrent 同步种子, 文件和下载器快照, 并以逻辑路径关联本机文件.

## 配置

必须配置 `QB_URL`, `QB_USERNAME`, `QB_PASSWORD`, `PG_HOST`, `PG_USER`, `PG_PASSWORD`, `PG_DB` 和 `FOLDER_IDS`. `QB_PORT` 与 `PG_PORT` 可省略.

`FOLDER_IDS` 为 folder ID 到本机根目录的 JSON 对象, 格式见 [media 命令](media.md). qBittorrent 返回的绝对地址必须能映射到其中一个根目录.

当前目录的 `.env` 可提供配置, 进程环境变量优先. 文件必须能在运行命令的主机上访问.

## 运行

```bash
cargo run --bin qb
```

`qb` 不提供 `--help`; 不要把该参数当作只读操作.

## 同步行为

1. 获取完整种子列表, 每个种子的文件列表和原始 torrent 内容. 种子级 API 失败时不刷新 `in_qb`.
2. 在事务中重建 `in_qb`, upsert `torrent` 和 `torrent_file`, 删除本次快照中已不存在的种子文件, 并读取 Torrent File 与 Path File 的哈希.
3. 同一文件两处哈希冲突时记录错误并以 Path File 为准.
4. 已有哈希直接复用. 两边都没有哈希时, 只有在本机文件可访问且大小匹配时计算 SHA-256.
5. 成功访问且路径可映射的文件 upsert `path` 和 `path_file`. 同时刷新 `torrent_file.file_size` 和可用的 SHA-256.
6. `qb` 不写 `media_file`, 不计算 MD5. 单文件映射或读取失败不会阻止其他文件提交, 命令最后返回非零状态.

数据库使用 `torrent.torrent_hash_v1`, `torrent_file.torrent_hash_v1`,
`torrent_file.relative_path`, `torrent_file.file_size`, `torrent_file.file_sha256`
和 `in_qb.torrent_hash_v1`. 逻辑路径结构见[路径和媒体数据库](../database-path.md).

## 输出和失败处理

输出包含登录, 获取快照, 同步种子并查询哈希, 检查文件, 写入路径和哈希这五个阶段的耗时, 以及总耗时. 汇总包括种子数, 文件记录数, 哈希复用和新计算数, 路径记录数及失败数.

单个文件错误会输出具体原因并继续处理. 若最终存在失败, 命令返回非零状态, 但成功记录已经提交. 文件不存在, 大小不匹配和需要计算哈希的空文件都会报告错误. 处理输出时不要把非零状态理解为所有写入均已回滚.
