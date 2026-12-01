# path

`path` 全量扫描指定文件夹的普通文件, 将地址和文件元数据同步到 PostgreSQL `path` 表. 数据库使用 `folder_id` 和正斜杠分隔的 `related_path`, 不保存本机绝对路径.

扫描和同步逻辑由 `anime-tool-library` 提供, media_watch 的网页索引任务也复用该实现.

## 配置和运行

配置 `FOLDER_IDS`, 以及 `PG_HOST`, `PG_USER`, `PG_PASSWORD`, `PG_DB` 和可选的 `PG_PORT`. 当前目录的 `.env` 可提供配置, 进程环境变量优先. 根目录映射和路径规则见 [media 配置](media.md).

```bash
cargo run --bin path -- qb
cargo run --bin path -- qb archive
```

必须指定一个或多个已配置的 folder ID, 不允许重复. `path` 不提供 `--help`; 不要把该参数当作只读操作.

## 同步行为

- 递归扫描指定根目录下的普通文件, 不筛选扩展名, 不计算哈希. 非普通文件不会作为普通文件索引.
- 所有指定目录扫描成功后, 在事务中插入或更新发现的路径, 包括大小, 可用的创建和修改时间, 以及本次 `update_time`.
- 从所选 folder ID 删除本次扫描中不存在的路径; 相关 `path_file` 行会随之级联删除. 应先确认根目录及其挂载内容完整.
- 目录读取或路径校验失败时, 扫描不会进入写库阶段. 写库失败时事务回滚.
- CLI 的调用方式, 环境变量和数据库语义保持不变, 进度事件由入口映射到终端进度显示.

后续可运行 [`media`](media.md) 索引媒体文件, 或运行 [`qb`](qb.md) 同步下载器和文件哈希.
