# 环境变量配置

项目唯一的配置示例是 [`examples/.env.example`](../examples/.env.example).
表中数值范围均包含端点, `-` 表示没有默认值.
服务构建, 部署和配置文件准备见[服务部署文档](service-deployment.md).
Docker Compose 读取根目录 `.env`, 进程环境变量优先.

工具在当前工作目录查找 `.env`, 已设置的进程环境变量优先; 因此建议从
仓库根目录运行. 不同工具只校验自己使用的变量.
服务进程本身不读取 `.env`, 由 Compose 传入所需变量.
不要把示例中的占位密码用于实际部署. 密码中的特殊字符应按 `.env` 语法
正确引用; Compose 中的 `$` 需要适当转义.

## 端口和媒体目录

| 变量               | 使用方                             | 默认值  | 格式和含义                                                                                        |
| ------------------ | ---------------------------------- | ------- | ------------------------------------------------------------------------------------------------- |
| `MEDIA_WATCH_PORT` | 根 Compose                         | -       | 必填, 宿主机 TCP 端口, 映射 media_watch 的 `8080`.                                                |
| `MEDIA_DIR`        | 根 Compose 和示例 Compose          | -       | 必填, 宿主机媒体目录的绝对路径, 只读挂载到容器 `/media`. |
| `VIEW_WATCH_PORT`  | 两份 Compose                       | `56082` | 宿主机 TCP 端口, 映射 view_watch 的 `8080`.                                                       |
| `MEDIA_FOLDER_ID`  | media_watch                        | -       | 必填, 单个媒体挂载对应的数据库 folder ID, 为 1 到 64 个 ASCII 字母, 数字, `_` 或 `-`. |
| `FOLDER_IDS`       | `path`, `media`, `qb`              | -       | 非空 JSON 对象, 将 folder ID 映射到宿主机绝对目录. ID 格式与 `MEDIA_FOLDER_ID` 相同. |

例如 `FOLDER_IDS='{"qb":"/srv/videos","archive":"/srv/archive"}'`.
服务只挂载 `MEDIA_DIR` 指定的一个目录到 `/media`, `MEDIA_FOLDER_ID` 必须与数据库中的
目录 ID 一致. 工具使用同一个目录时, `FOLDER_IDS` 的对应项必须指向
同一宿主机目录. 具体配置见[服务部署文档](service-deployment.md).

## PostgreSQL

| 变量                 | 使用方                    | 默认值              | 格式和含义                            |
| -------------------- | ------------------------- | ------------------- | ------------------------------------- |
| `PG_HOST`            | 两服务和 PostgreSQL 工具  | -                   | 数据库主机名或 IP.                    |
| `PG_PORT`            | 两服务和 PostgreSQL 工具  | 驱动默认端口 `5432` | `1..65535` 的整数; 两份 Compose 必填. |
| `PG_USER`            | 两服务和 PostgreSQL 工具  | -                   | 共享数据库用户名.                     |
| `PG_PASSWORD`        | 两服务和 PostgreSQL 工具  | -                   | 共享数据库密码.                       |
| `PG_DB`              | 两服务和 PostgreSQL 工具  | -                   | 所有数据库工具和服务使用的数据库名.   |
| `PGRST_DB_SCHEMAS`   | 两份 Compose 的 PostgREST | `public`            | 逗号分隔的数据库 schema 名称.         |
| `PGRST_DB_ANON_ROLE` | 两份 Compose 的 PostgREST | `watch_user`        | 匿名请求使用的数据库角色.             |

`PG_HOST` 必须同时能从容器和运行工具的主机访问. 容器中的 `127.0.0.1`
指容器自身, 不代表宿主机. Compose 将这些字段映射到 PostgREST 的 libpq
环境变量, 不拼接数据库 URI. 使用共享账号增加权限范围及凭据泄露影响;
管理员应审核账号及其继承权限, 只授予所需权限, 并确认该账号允许
切换到 `PGRST_DB_ANON_ROLE`. 不要使用管理员账号作为匿名角色.
PostgREST 的匿名角色权限仍需单独审查, 参考[服务部署文档](service-deployment.md#数据库权限和迁移).
PostgREST 内部端口固定为 `3000`, Compose 设置的 `PGRST_SERVER_PORT`
不是用户配置项, 且不发布到宿主机.

所有数据库工具使用 `PG_DB`. **升级前务必核对写入目标**:
`set-ids`, `bgm`, `mikan`, `ddp`, `ddp-pkg`, `ddp-danmaku-db`
和 `kg-play` 原来固定连接 `main`, 现在改用 `PG_DB`.
尤其 `set-ids` 会事务性清空并覆盖目标数据库的 `public.ids`.
`ods2pg` 的命令行连接参数
优先于环境变量. 工具的 PostgreSQL 连接使用 `NoTls`.

## media_watch 运行设置

| 变量                                       | 默认值 | 格式和含义                                                |
| ------------------------------------------ | ------ | --------------------------------------------------------- |
| `MEDIA_WATCH_MAX_PROCESSES`                | `2`    | 整数 `2..16`, 媒体子进程总预算.                           |
| `MEDIA_WATCH_STARTUP_TIMEOUT_SECONDS`      | `90`   | 整数秒 `10..600`, 媒体子进程启动超时.                     |
| `MEDIA_WATCH_DANMAKU_ENABLED`              | `true` | `true` 或 `false`, 弹幕默认可见性.                        |
| `MEDIA_WATCH_DANMAKU_FONT_SIZE`            | `28`   | 有限数字 `12..72`, CSS 像素.                              |
| `MEDIA_WATCH_DANMAKU_OUTLINE_WIDTH`        | `1.5`  | 有限数字 `0..6`, 描边宽度.                                |
| `MEDIA_WATCH_DANMAKU_OPACITY`              | `0.9`  | 有限数字 `0.1..1`, 不透明度.                              |
| `MEDIA_WATCH_DANMAKU_DISPLAY_AREA_PERCENT` | `75`   | 有限数字 `10..100`, 滚动弹幕使用的画面高度百分比.         |
| `MEDIA_WATCH_DANMAKU_TIME_OFFSET_SECONDS`  | `0`    | 有限数字 `-120..120`, 播放时间偏移秒数.                   |

页面始终使用深色主题; `/api/config` 保留 `default_dark_mode: true`.
缺少必填值或值不符合范围时服务启动失败. Compose 对未设置或空的可选项
使用上表默认值; 直接运行服务时, 已设置的空值不会被当成未设置.

缓存生成采用单任务抢占式调度, 当前播放缓存优先, 其余任务保留排队位置.
每次生成使用启动时检测到的进程可用 CPU 并行度设置视频解码, 编码和滤镜线程,
不再读取 `MEDIA_WATCH_FFMPEG_THREADS` 和
`MEDIA_WATCH_MAX_TOTAL_FFMPEG_THREADS`. 旧配置可以删除.
若需要限制 CPU 使用范围, 应在运行环境设置容器 CPU 限额或 CPU 亲和性.
线程数表示并行度提示, 不保证所有视频均能达到 100% CPU 利用率.
进程名额限制仍为媒体探测和分片校验保留空间.

## 工具和 API

| 变量                   | 默认值                            | 格式和含义                                                                 |
| ---------------------- | --------------------------------- | -------------------------------------------------------------------------- |
| `QB_URL`               | -                                 | `qb` 必填, 不带用户名密码的 HTTP 或 HTTPS Web API 基础 URL.                |
| `QB_PORT`              | -                                 | 可选整数 `1..65535`, 覆盖 `QB_URL` 中的端口.                               |
| `QB_USERNAME`          | -                                 | `qb` 必填的用户名.                                                         |
| `QB_PASSWORD`          | -                                 | `qb` 必填的密码.                                                           |
| `ANIME_TOOL_CACHE_DIR` | -                                 | Dandanplay 缓存工具和 `render-ass` 使用的缓存目录路径.                     |
| `ANIME_TOOL_APPID`     | -                                 | Dandanplay API AppID, media_watch 在线识别和弹幕同步必填.                  |
| `ANIME_TOOL_APPSECRET` | -                                 | Dandanplay API AppSecret, media_watch 在线识别和弹幕同步必填.               |
| `BANGUMI_API_BASE`     | `https://api.bgm.tv`              | `bgm` 使用的 HTTP 或 HTTPS API 基础 URL.                                   |
| `DANDANPLAY_API_BASE`  | `https://api.dandanplay.net`      | 数据库同步工具和 media_watch 在线识别及弹幕同步使用的 HTTP 或 HTTPS API 基础 URL. |
| `MIKAN_RSS_BASE`       | `https://mikanani.me/RSS/Bangumi` | `mikan` 使用的 HTTP 或 HTTPS RSS URL.                                      |
| `REQUEST_TIMEOUT`      | `15`                              | 正整数秒, 同步工具和 media_watch 在线识别及弹幕同步的单次 HTTP 请求超时.    |
| `REQUEST_DELAY`        | `0.2`                             | 有限的非负秒数, 同步工具相邻请求间隔.                                      |
| `XDG_CONFIG_HOME`      | 系统配置目录                      | 配置根目录路径, Dandanplay 工具从其下的 `anime-tool/config.json` 读取配置. |

Dandanplay 的命令行选项优先于环境变量, 环境变量优先于 JSON 配置文件.
缓存命令使用固定的 Dandanplay API 地址, 不读取 `DANDANPLAY_API_BASE`.
media_watch 不读取工具的 JSON 配置文件; 缺少凭据时服务仍可启动,
但识别和在线弹幕同步操作会失败并提示检查服务端配置. 数据库弹幕读取不需要凭据.
`bgm-pkg` 的 API 地址和请求时间由命令行选项配置, 不使用上述同步变量.

## kg-play 和前端开发

| 变量                | 默认值                  | 格式和含义                                       |
| ------------------- | ----------------------- | ------------------------------------------------ |
| `KG_PLAY_MPV`       | `mpv`                   | MPV 可执行文件名或路径.                          |
| `KG_PLAY_FONT`      | `sans-serif`            | 弹幕字体名称.                                    |
| `KG_PLAY_FONT_SIZE` | `24`                    | 有限数字 `8..60`, 弹幕字号.                      |
| `KG_PLAY_ALPHA`     | `0.7`                   | 有限数字 `0.05..1`, 弹幕不透明度.                |
| `KG_PLAY_BORDER`    | `1`                     | 有限数字 `0..8`, 描边宽度.                       |
| `KG_PLAY_OFFSET`    | `0`                     | 有限数字 `-600..600`, 弹幕偏移秒数.              |
| `KG_PLAY_SPEED`     | `1`                     | 有限数字 `0.5..3`, 滚动速度倍率.                 |
| `KG_PLAY_DENSITY`   | `1`                     | 有限数字 `0.1..1`, 弹幕密度比例.                 |
| `KG_PLAY_BOLD`      | `false`                 | 不区分大小写的 `true/false`, `1/0` 或 `yes/no`.  |
| `KG_PLAY_VISIBLE`   | `true`                  | 同上, 控制弹幕初始可见性.                        |
| `WATCH_DEV_REST`    | `http://127.0.0.1:3000` | view_watch Vite 开发服务器的 PostgREST 代理 URL. |

`kg-play` 的对应命令行选项优先于环境变量. `WATCH_DEV_REST` 由 Vite
配置读取开发进程环境, 不自动读取仓库根目录 `.env`, 也不进入生产构建;
使用时需在启动开发服务器前导出或在命令前设置.

## 旧字段迁移

将旧 `PORT` 改为 `MEDIA_WATCH_PORT`. media_watch 不再读取 `FOLDER_IDS`,
应设置单个 `MEDIA_FOLDER_ID` 并将其目录挂载到 `/media`.
工具仍使用 `FOLDER_IDS`; 原 `MEDIA_FOLDERS` 应重命名为 `FOLDER_IDS`.
原进程设置 `MAX_PROCESSES`, `STARTUP_TIMEOUT_SECONDS` 和所有浏览器
`DANMAKU_*` 设置加上 `MEDIA_WATCH_` 前缀.
删除 `FFMPEG_THREADS`, `MAX_TOTAL_FFMPEG_THREADS` 及其带
`MEDIA_WATCH_` 前缀的版本, 编码线程改为自动检测 CPU 并行度.
删除 `DEFAULT_DARK_MODE`, 界面固定深色.
删除 `PGRST_DB_URI`, 改用共享的 `PG_*` 设置.
这些旧字段均不再读取, 请手动修改自己的 `.env`.

共享库旧字段 `POSTGRESQL_URL`, `POSTGRESQL_PORT`, `POSTGRESQL_USERNAME`,
`POSTGRESQL_PASSWORD` 和 `POSTGRESQL_DATABASE` 改为 `PG_HOST`, `PG_PORT`,
`PG_USER`, `PG_PASSWORD` 和 `PG_DB`. 旧 `QBITTORRENT_URL` 改为 `QB_URL`,
qBittorrent 端口不再复用 `PORT`, 而使用 `QB_PORT`. 这些旧字段不再读取.
旧 `DANDAN_APP_ID` 和 `DANDAN_APP_SECRET` 不被当前工具读取, 请改用
`ANIME_TOOL_APPID` 和 `ANIME_TOOL_APPSECRET`. 旧 `CONFIG_DIR`, `DATA_DIR`
和 `CACHE_DIR` 不是当前服务的配置项.
