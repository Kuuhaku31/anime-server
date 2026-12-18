# 服务部署

本指南说明 `media_watch` 和 `view_watch` 的 Compose 部署, 数据库权限和日常维护.
环境变量的默认值和范围见[环境变量参考](environment.md).
以下命令均从仓库根目录运行.

## 部署前准备

准备 Docker Compose, 可由容器和工具主机访问的 PostgreSQL, 以及已创建并填充所需
数据表和视图的数据库. 服务不会创建数据库结构.

复制配置模板:

```sh
cp examples/.env.example .env
```

按需编辑 `.env`, 设置 PostgreSQL 连接, `MEDIA_WATCH_PORT`, `MEDIA_DIR`,
`MEDIA_FOLDER_ID` 和 `VIEW_WATCH_PORT`. `MEDIA_DIR` 必须是 Docker daemon 可访问的
宿主机绝对路径, 且与数据库中 `MEDIA_FOLDER_ID` 的目录记录对应.
媒体目录以只读方式挂载到 `/media`; Compose 不会自动创建缺失的源目录.

`FOLDER_IDS` 供 `path`, `media` 和 `qb` 工具使用, 可列出多个根目录.
当工具与服务索引同一目录时, 必须让对应 ID 和目录路径一致.
对目录执行索引前, 先确认 folder ID 和实际目录的对应关系.

根目录 `docker-compose.yml` 启动播放器, 网页和内部 PostgREST.
`examples/compose.yml` 提供相同部署结构的配置示例. Compose 中的 `$` 字符需按
Compose 语法写成 `$$`; 其他值按 `.env` 和 YAML 规则引用.
配置展开结果和容器环境可能包含凭据, 不要分享或提交.

## 数据库权限

`media_watch` 运行账号需要数据库 `CONNECT` 和 schema `USAGE`, 并需读取
`public.path`, `public.path_file`, `public.media_file`,
`public.dandanplay_danmaku`, `public.dandanplay_episode` 和
`public.dandanplay_anime`.

按启用的功能授予以下列级写权限:

- 播放配置: 更新 `media_file.watch_position` 和三个流索引列.
- 剧集关联和识别: 更新 `media_file.ddp_epi_id`.
- 网页媒体索引: 插入和更新已扫描的 `path` 字段, 删除所选目录的过期路径,
  插入或更新 `path_file` 哈希, 插入或更新 `media_file` 内容哈希和文件大小.
- 弹幕同步: 对 `dandanplay_danmaku` 执行 `INSERT` 和 `UPDATE`.
- 番剧信息刷新: 对 `dandanplay_anime` 和 `dandanplay_episode` 执行 `INSERT`
  和 `UPDATE`.

详细读写边界见[media_watch 数据库契约](media_watch/database.md).
只授予对应功能所需权限, 不授予不必要的 DDL 或数据库管理权限.

`view_watch` 的 `view_watch_episode` 视图需提供 `rating`,
`bgm_epi_airdate`, `bgm_epi_weekday` 和 `mikan_rss_title` 等页面读取字段.
动画 ID 页面需要按既定顺序提供 18 列的 `view_ids`, 具体字段见
[ID 列表与关联视图](tools/ids-schema.md). 升级旧数据库时先完成下节备份和一次性迁移,
由 `ids` 表所有者安装 `servers/view_watch/database/ids-order.sql`.
首次扩展样式时, 由动画表和视图所有者安装 `bangumi-anime-style.sql`, 再运行授权脚本.
已有 identity 结构时不要重跑 `ids.sql`; 已有 color/class 时也不要重跑样式迁移.
`watch_episode` 使用 `rating` 字段. 管理员可审阅并应用当前授权脚本:

```sh
psql -v ON_ERROR_STOP=1 \
  -h "$PG_HOST" -p "$PG_PORT" -U "$PG_ADMIN_USER" -d "$PG_DB" \
  -f servers/view_watch/database/grants.sql
```

执行前需在 shell 中设置连接参数和具备授权能力的管理员账号, 并通过安全方式提供密码.
根目录 `.env` 不会自动导出为 shell 环境变量.
脚本创建 `watch_user` 和 `watch_gateway`, 并授权视图查询及网页所需写入.
请先审阅脚本, 再确认实际有效权限和 `PUBLIC` 授权.
数据库视图必须已经提供网页依赖的列; `episode_airdate.sql` 是观看视图定义来源,
`ids.sql` 是有序 ID 表和原 16 列关联视图的一次性迁移来源,
`bangumi-anime-style.sql` 将动画表和视图扩展为支持颜色与分类的新契约.
`watch_user` 拥有 `view_ids` 的 SELECT, `save_ids_order` 和
`save_bangumi_anime_style` 的 EXECUTE,
不授予 `ids` 的直接读写权限. 顺序函数校验完整快照与排列后才重建 identity,
不允许通过网页增加, 删除或替换动画 ID.
样式函数只更新已有动画的 color/class, 用旧值快照拒绝并发覆盖,
不修改同步时间, 不授予网页角色 `bangumi_anime` 的直接 UPDATE.
PostgREST 使用 `PGRST_DB_ANON_ROLE` 作为匿名角色.
连接账号 `PG_USER` 必须能够切换到该角色. 当前授权脚本将 `watch_user` 授予
`watch_gateway`; 使用其他连接账号时, 管理员需单独配置相应的角色成员关系.

## ids 迁移前完整备份

任何本次迁移, 样式或顺序函数安装及授权修改之前, 先将目标数据库完整备份到 `/mnt/C/bk`.
备份包括 schema, 全部数据, 视图, 约束, 索引, 所有者及授权, 不按表过滤.
`--create` 保存数据库创建信息. 集群级角色不属于单个数据库备份, 跨集群恢复时需
预先准备角色和扩展.

下面命令假定已通过安全方式设置 `PG_*`, 不会自动读取根目录 `.env`.
使用不输出密码的 libpq 环境变量连接, 不把密码写入命令参数或日志.

```sh
(
  set -eu
  umask 077
  export PGHOST="$PG_HOST" PGPORT="$PG_PORT" PGUSER="$PG_USER" PGDATABASE="$PG_DB"
  export PGPASSWORD="$PG_PASSWORD"
  backup="/mnt/C/bk/${PG_DB}-before-ids-$(date -u +%Y%m%dT%H%M%SZ)-$$.dump"
  test -d /mnt/C/bk && test -w /mnt/C/bk
  test ! -e "$backup" && test ! -e "$backup.partial"
  pg_dump --no-password --format=custom --create --lock-wait-timeout=10s \
    --file="$backup.partial"
  test -s "$backup.partial"
  pg_restore --create --list "$backup.partial" > "$backup.toc"
  pg_restore --create --file=/dev/null "$backup.partial"
  ln "$backup.partial" "$backup"
  rm -- "$backup.partial"
  sha256sum "$backup" > "$backup.sha256"
  printf 'Backup: %s\n' "$backup"
)
```

任一步失败即停止, 不继续数据库修改. 恢复清单检查对象清单, 全档案读取检查压缩
数据块可读性, 但不替代隔离环境中的实际恢复演练. 保留备份和校验文件, 不提交到 Git.
首次升级应先在隔离数据库恢复备份并验证迁移, 再对原目标执行:

```sh
psql -X -v ON_ERROR_STOP=1 \
  -h "$PG_HOST" -p "$PG_PORT" -U "$PG_USER" -d "$PG_DB" \
  -f servers/view_watch/database/ids.sql
psql -X -v ON_ERROR_STOP=1 \
  -h "$PG_HOST" -p "$PG_PORT" -U "$PG_USER" -d "$PG_DB" \
  -f servers/view_watch/database/ids-order.sql
psql -X -v ON_ERROR_STOP=1 \
  -h "$PG_HOST" -p "$PG_PORT" -U "$PG_USER" -d "$PG_DB" \
  -f servers/view_watch/database/bangumi-anime-style.sql
psql -X -v ON_ERROR_STOP=1 \
  -h "$PG_HOST" -p "$PG_PORT" -U "$PG_USER" -d "$PG_DB" \
  -f servers/view_watch/database/grants.sql
```

迁移为一次性操作, 再次运行会拒绝已迁移的结构. 使用原对象所有者执行, 自定义授权,
表设置或未知依赖需先审阅. 迁移重新绑定观看视图依赖, 不级联删除其他对象.
迁移后确认 `ids` 的原有行仍在, `view_ids` 每个 index 一行, 列顺序正确且网页角色
不能直接写入 `ids`. 新版 Nginx 只开放 `/rest/view_ids` 的 GET/HEAD 和
`/rest/rpc/save_ids_order` 和 `/rest/rpc/save_bangumi_anime_style` 的 POST;
发布新版静态网页时也需要更新该代理配置.
上线前用回滚事务核对默认顺序保存, 重复 ID, 不完整排列和过期快照,
确认授权仅允许受限函数, 不放开表写入或任意 RPC.

从已有 16 列 IDs 视图升级样式功能时, 备份后只执行
`bangumi-anime-style.sql` 和 `grants.sql`, 不重新迁移 IDs 或重建默认顺序.
该迁移在动画表末尾添加 `color integer` 和 `class text`, 在视图末尾追加同名两列;
原列类型, 视图对象和已有授权保持不变, 历史动画的新字段均为 NULL.
遇到已迁移字段, 非预期列, 所有者或动画表触发器时会拒绝执行, 需先审阅.
验证应覆盖 RGB 边界, NULL, 分类空白, 404/409, 重复 IDs 共享和同步 upsert 保留样式.

## 构建和启动

检查配置并构建:

```sh
docker compose config --quiet
docker compose build
docker compose up -d
docker compose ps
```

也可使用 `docker compose up -d --build`.
按 `.env` 中的端口检查健康状态:

```sh
curl --fail "http://127.0.0.1:${MEDIA_WATCH_PORT}/health"
curl --fail "http://127.0.0.1:${VIEW_WATCH_PORT}/health"
```

`media_watch` 在容器内监听 `8080`, 媒体源只读挂载到 `/media`,
HLS 缓存存入 Docker named volume `anime-server-cache`.
播放器读取已索引媒体; 可从页面启动索引任务, 或使用
[`path`](tools/bin/path.md) 和 [`media`](tools/bin/media.md) 命令.

如需单独部署 view_watch:

```sh
docker compose --env-file .env \
  -f servers/view_watch/docker-compose.yml up -d --build
```

此 Compose 只启动 view_watch 和内部 PostgREST. 不要让它与根 Compose 同时占用相同的
`VIEW_WATCH_PORT`.

## 服务边界和安全

两个网页服务都没有内置用户认证. `view_watch` 可修改媒体关联, 观看记录,
动画颜色与分类以及 IDs 默认顺序;
`media_watch` 可读取媒体目录并写入索引及播放元数据.
不要将服务直接暴露给不可信网络. 外部访问应使用可信反向代理,
对整个站点和写入接口提供 HTTPS, 身份认证和访问控制.

PostgREST 仅在 Compose 网络内部监听 `3000`, 不发布到宿主机.
所有服务共用 `.env` 中的 `PG_USER` 连接数据库, 因此应评估该账号对两个服务所需
表的有效权限以及凭据泄露影响.

## 日常维护

本项目每次完成修改并通过必要检查后, 都需要重新部署受影响的服务并确认线上效果,
除非用户明确要求本次不要部署. 仅完成本地构建不视为交付完成.
部署时先确认实际运行主机及其 Compose 配置, 沿用线上端口, 数据库配置和持久化数据,
只替换受影响服务, 不因本机 Docker 未启动而重启无关服务.

构建必须使用本次修改后的源码. 若远端工作区尚未同步, 可传输不含 `.env`, 凭据和数据
的临时构建上下文, 在部署主机构建镜像. 保留旧镜像作为回退版本, 验证新镜像后再通过
`docker compose up -d --no-deps --no-build <服务名>` 替换对应服务.
完成后检查实际 HTTPS 入口和本次修改的交互, 清理临时文件, 不删除回退镜像或数据卷.

```sh
docker compose logs -f
docker compose up -d --build
docker compose down
```

修改 `.env` 或目录映射后执行 `docker compose up -d` 使容器使用新配置.
普通容器重建会保留 HLS 缓存. `docker compose down -v` 会删除 named volume
及其中的缓存文件, 执行前确认无需保留.

## 本地开发和测试

Rust 工作区包含媒体服务后端和共享库:

```sh
cargo test --workspace --locked
```

构建播放器前端:

```sh
cd servers/media_watch/frontend
npm ci --ignore-scripts --no-audit --no-fund
npm run build
npm test
```

构建 view_watch:

```sh
cd servers/view_watch
npm ci --ignore-scripts --no-audit --no-fund
npm run build
```

view_watch 开发服务器默认将 `/rest` 代理到 `http://127.0.0.1:3000`.
可通过开发进程的 `WATCH_DEV_REST` 指定其他 PostgREST 地址.
更多测试和调试说明见[media_watch 开发文档](media_watch/development.md).
