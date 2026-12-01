# media

媒体命令只处理数据库 Path 表中指定文件夹的媒体记录, 不扫描目录, 不插入或删除 Path 行.
哈希查询, 并行计算和数据库写入逻辑由 `anime-tool-library` 提供,
media_watch 的网页索引任务复用同一实现.

## 配置和运行

在 `.env` 或进程环境中设置 `FOLDER_IDS`, 值为 folder ID 到本机根目录的 JSON 对象:

```env
FOLDER_IDS='{"qb":"D:\\qb\\downloads","archive":"/mnt/archive/anime"}'
```

Windows 盘符路径在 Linux/WSL 下按 `/mnt/<drive>/...` 映射. 每个 ID 必须由 1 到 64 个 ASCII 字母, 数字, `_` 或 `-` 组成. 根目录必须为绝对路径.

运行 `cargo run --bin media -- <folder_id> [folder_id ...]`. 必须指定一个或多个已配置的 folder ID. 数据库连接使用 `PG_HOST`, 可选 `PG_PORT`, `PG_USER`, `PG_PASSWORD` 和 `PG_DB`. 当前目录的 `.env` 可提供配置, 进程环境变量优先.

## 索引行为

- 查询 `path LEFT JOIN path_file LEFT JOIN media_file`, 只选择指定文件夹中的常见视频扩展名.
- 复用 Path File 中已有 SHA-256. 缺失 SHA-256 时计算完整 SHA-256 和前 16 MiB MD5.
- 已有 SHA-256 但缺少 MD5 或 Media File 时只计算前 16 MiB MD5.
- 完整内容元数据已存在时不读取文件.
- 多个文件使用独立线程并行计算哈希, 线程数取可用 CPU 数, 待处理文件数和 8 的最小值; 单个文件仍按顺序读取. 每个线程使用独立缓冲区, CLI 展示聚合进度.
- upsert `path_file` 和 `media_file`. 更新时保留 Dandanplay ID, `offset`, `watch_position` 和流索引.
- 单个文件读取或校验失败时记录错误并继续处理其他文件. 成功项仍会提交, 最终有失败时命令返回非零状态.

[`path`](path.md) 命令负责目录扫描和 Path 行生命周期. `media` 不会创建或删除 Path 记录.

## 媒体识别

运行 `cargo run --bin media-identify` 识别 `ddp_epi_id IS NULL` 且有关联逻辑路径的文件. 命令从 `media_file` 读取 `file_sha256`, `file_size` 和 `pre16mib_md5`, 从逻辑相对路径取文件名, 并使用 Dandanplay `hashOnly` 匹配.

成功且精确匹配时写入剧集 ID. 接口明确返回未精确匹配时写入 `-1`. 请求失败或写入失败时保留 NULL 并报告错误. 已写入 `-1` 的记录不会自动重试.
