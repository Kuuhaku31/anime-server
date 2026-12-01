# 服务构建与部署

本文集中说明 `media_watch` 和 `view_watch` 的构建, 部署和运维.
全部环境变量及格式见[环境变量文档](environment.md).
以下命令除特别说明外均在仓库根目录执行.

## 部署前准备

安装 Docker 和 Docker Compose, 并准备服务与工具均可访问的 PostgreSQL.
数据库的表和视图应已存在; 服务不会创建或迁移数据库结构.
两个服务和工具共用 `PG_HOST`, `PG_PORT`, `PG_USER`, `PG_PASSWORD`
和 `PG_DB`. 使用共享账号会扩大权限范围和凭据泄露影响,
应由管理员审核有效权限, 不要将管理员账号作为 PostgREST 匿名角色.

```sh
cp examples/.env.example .env
```

编辑 `.env`, 设置数据库连接, 端口, `MEDIA_DIR` 和 `MEDIA_FOLDER_ID`.
根目录现用配置文件为 `docker-compose.yml`, 已纳入版本控制; `.env` 仍不跟踪.
可参考 `examples/compose.yml` 调整部署配置, 不要将实际凭据写入 Compose.
将 `MEDIA_DIR` 设为唯一媒体目录的宿主机绝对路径, Compose 将其只读挂载到 `/media`.
`MEDIA_FOLDER_ID` 必须是该目录在数据库中的 ID. 工具使用的 `FOLDER_IDS`
仍可包含多个目录, 其中同名 ID 应指向同一个宿主机目录.
服务不会自动生成挂载或验证 ID 与实际挂载是否一致.
更换挂载目录或 ID 前, 务必核实两者对应关系: 扫描会删除该 ID 下
数据库中不再存在的路径. 路径 API 由旧的 `/media/<folder_id>/<path>`
改为 `/media/<path>`, 外部客户端需同步更新.

示例使用 `create_host_path: false`, 目录不存在时 Docker 不会自动创建.
映射路径不能包含 `.` 或 `..` 路径段, 并须能被工具运行环境和 Docker
daemon 访问. 远程 daemon 和跨平台环境下相同路径可能指向不同位置.
Compose 文件中的字面 `$` 必须写成 `$$`; 其他特殊字符应按 YAML 和
`.env` 语法处理. Compose 配置或容器环境可能被有宿主机访问权限的用户读取,
不要提交实际凭据, 并按需使用部署平台的密钥管理.

## 缓存调度和 CPU

缓存生成会优先处理当前播放项, 其他任务让出资源后保留分片并自动续接.
编码和滤镜线程按进程可用 CPU 自动设置, 不再读取
`MEDIA_WATCH_FFMPEG_THREADS` 和 `MEDIA_WATCH_MAX_TOTAL_FFMPEG_THREADS`.
需要限制 CPU 使用时, 在用户维护的 Compose 中设置容器 CPU 限额或亲和性.
切换播放不会删除旧缓存; 多个浏览器共享服务级优先项, 最近处理的选择生效.

## 数据库权限和迁移

`media_watch` 需要数据库 `CONNECT`, schema `USAGE`, 对
`public.path`, `public.path_file`, `public.media_file` 和
`public.dandanplay_danmaku`, `public.dandanplay_episode` 和
`public.dandanplay_anime` 的 `SELECT`, 以及对 `media_file` 播放配置列和
`ddp_epi_id` 的 `UPDATE`. 若启用网页媒体索引任务, 还需允许对 `path` 插入和更新已扫描
路径字段并删除所选目录的过期行, 对 `path_file` 插入和更新哈希, 以及对
`media_file` 插入或更新 `file_sha256`, `pre16mib_md5` 和 `file_size`.
网页 "从 DDP 获取并保存" 还需对 `dandanplay_danmaku` 执行 `INSERT`
和 `UPDATE`, 写入弹幕内容, 解析字段, 原始参数和 `update_at`.
文件展开区的 "刷新番剧信息" 还需对 `dandanplay_anime` 和
`dandanplay_episode` 执行 `INSERT` 和 `UPDATE`, 使用与 `ddp-pkg`
相同的完整字段 upsert 和事务保存逻辑, 不删除 API 未返回的历史剧集.
具体契约见[媒体数据库文档](media_watch/database.md). 这些权限扩大了
服务可执行的写入范围, 上线前应在隔离环境审阅实际 SQL 和所需权限,
避免授予不必要的 DDL 权限.

部署 `view_watch` 前, 备份并审阅
`servers/view_watch/database/rename_episode_rating.sql`.
如果数据库仍使用 `watch_episode.reating`, 由管理员执行一次迁移,
将其及视图输出列重命名为 `rating`. 迁移保留数据和既有授权,
并重命名评分检查约束. 如果已经使用 `rating`, 不要重复执行;
执行前确认其他客户端不再依赖旧字段.

在隔离环境审阅 `servers/view_watch/database/grants.sql`, 然后由管理员
对实际目标数据库执行. 下例中的 `PG_HOST`, `PG_PORT`, `PG_DB` 和
管理员账号 `PG_ADMIN_USER` 必须事先在当前 shell 中设置;
根目录 `.env` 不会自动导出为 shell 变量. 按 PostgreSQL 的安全方式
提供管理员密码, 不要将其写入命令行.

```sh
psql -v ON_ERROR_STOP=1 -h "$PG_HOST" -p "$PG_PORT" -U "$PG_ADMIN_USER" -d "$PG_DB" -f servers/view_watch/database/grants.sql
```

脚本创建无密码的 `watch_gateway` 登录角色和 `watch_user` 非登录角色,
将后者授予前者. 共享的 `PG_USER` 不一定是 `watch_gateway`;
管理员必须确保共享账号有数据库 `CONNECT` 权限, 并可切换到
`PGRST_DB_ANON_ROLE`. 密码应安全设置并写入部署环境.
脚本授予匿名角色两个视图查询, `media_file.file_sha256/ddp_epi_id`
查询及 `ddp_epi_id` 更新, 以及 `watch_episode` 记录的查询, 插入,
更新和删除权限. PostgREST upsert 需要主键列的 `UPDATE` 权限;
Nginx 对 `watch_episode` 只开放 POST 和 DELETE.
脚本不创建 schema, 表或视图, 也不收窄同名角色或 `PUBLIC` 的既有权限.
上线前必须检查继承权限并撤销意外授权.

迁移和授权脚本通过 PostgreSQL 通知 PostgREST 刷新 schema 缓存.
如服务未接收通知, 需要重新加载 PostgREST schema 缓存.
不要自动对生产数据库执行迁移或授权.

## 构建并启动两个服务

```sh
docker compose config --quiet
docker compose build
docker compose up -d
docker compose ps
```

也可使用 `docker compose up -d --build` 构建并启动.
需要指定其他环境文件时, 可使用
`docker compose --env-file /path/to/file up -d`.
`docker compose config` 的输出可能包含凭据, 不要分享.

`media_watch` 在容器内监听 `8080`, 映射到 `MEDIA_WATCH_PORT`;
`view_watch` 的 Nginx 映射到 `VIEW_WATCH_PORT`, 默认 `56082`.
PostgREST 仅在 Compose 网络内监听 `3000`, 不发布到宿主机.
按 `.env` 中实际端口检查健康状态, 下面使用示例端口:

```sh
curl --fail http://127.0.0.1:15608/health
curl --fail http://127.0.0.1:56082/health
```

播放器需要数据库中存在路径和 SHA-256 媒体索引. 可在网页右侧扫描全部
配置目录, 也可对每个配置的 folder ID 执行以下命令, 将 `qb`
替换为实际 ID:

```sh
cargo run --bin path -- qb
cargo run --bin media -- qb
```

这些命令会修改 `PG_DB` 对应的数据库; `path` 还会删除该目录的过期路径.
执行前确认目标数据库, ID 和宿主机目录. 网页支持手动设置剧集 ID 或使用
Dandanplay 凭据在线识别. 弹幕控制台同样提供当前播放文件的
`ddp_epi_id` 编辑保存和文件识别, 保存空值可清除关联.
"刷新数据库" 和 "从 DDP 获取并保存" 分别读取数据库和在线同步弹幕,
后者使用相同凭据获取当前关联剧集的弹幕,
事务保存后刷新列表和画面. 文件展开区的 "刷新番剧信息" 使用已保存的
`ddp_epi_id` 查找本地所属动画, 没有本地剧集记录时按
`ddp_epi_id / 10000` 推导动画 ID. 校验在线动画包包含该剧集后,
事务更新番剧和全部剧集并刷新文件列表标题, 不修改媒体关联或中断播放.
批量动画元数据仍可由[工具](tools/README.md)同步.
数据库启用剧集外键时, 手动输入或识别到的 ID 必须先同步到本地剧集表.
播放器启动会验证 schema; 网页索引接口会读取
已选媒体挂载并写入上述索引表.

`view_watch` 没有内置认证. 能访问站点的用户可修改所有文件的剧集 ID
和观看记录, 也可直接调用 REST 接口批量修改. 外部访问必须通过可信
反向代理对整个站点和 `/rest/` 提供 HTTPS, 认证及访问控制;
同源资源也必须可信, 防止 XSS 利用用户的写入权限.
反向代理应指向运行站点的主机及其 `VIEW_WATCH_PORT`.

`media_watch` 同样没有内置认证. 能访问站点的用户可以播放已索引媒体,
并通过索引和剧集接口读取挂载中的目录, 修改索引数据库和共享剧集 ID.
不要将其直接暴露给不可信网络; 应通过可信反向代理对整个站点及写入接口
提供 HTTPS, 认证及访问控制.

## 日常操作和存储

```sh
docker compose logs -f
docker compose up -d --build
docker compose down
```

修改 `.env` 后使用 `docker compose up -d` 重新创建容器;
仅运行 `restart` 不会更新容器环境. 更改目录映射和挂载后可运行
`docker compose up -d --force-recreate`.
`media_watch` 的 HLS 缓存保存在 Docker named volume
`anime-server-cache`, 不使用 `/config`, `/data` 或 `config.json`.
普通重建保留缓存, `docker compose down -v` 会删除 named volume 和缓存.

## 单独部署 view_watch

从仓库根目录使用独立 Compose 文件和同一环境文件:

```sh
docker compose --env-file .env -f servers/view_watch/docker-compose.yml up -d --build
```

该部署只启动 `watch-web` 和内部 `watch-rest`, 不启动播放器或媒体挂载.
数据库权限和外部访问保护要求与联合部署相同.
应避免与联合部署同时占用相同的 `VIEW_WATCH_PORT`.

## 本地构建与开发

从仓库根目录构建 Rust 工作区, 其中包括 `media_watch` 后端:

```sh
cargo build
```

分别从仓库根目录执行以下两个代码块, 在各自的前端目录安装锁定的依赖并构建:

```sh
cd servers/media_watch/frontend
npm ci --ignore-scripts --no-audit --no-fund
npm run build
```

```sh
cd servers/view_watch
npm ci --ignore-scripts --no-audit --no-fund
npm run build
npm run dev
```

`view_watch` 开发代理默认将 `/rest` 转发到 `http://127.0.0.1:3000`,
可通过开发进程的 `WATCH_DEV_REST` 覆盖. 该地址不进入前端构建产物.
Compose 默认不暴露 PostgREST, 独立开发时需另行启动可访问的实例.
测试方法见[媒体开发文档](media_watch/development.md).
