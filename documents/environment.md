# 环境变量

本文列出 Compose, Rust 服务和命令行工具使用的当前环境变量.
配置示例见 [`examples/.env.example`](../examples/.env.example).
联合部署从仓库根目录读取 `.env`; Rust 工具通常也会读取当前工作目录中的
`.env`, 且进程环境变量优先. 服务容器只接收 Compose 明确传入的变量.

## 部署和媒体目录

| 变量 | 使用方 | 默认值 | 说明 |
| --- | --- | --- | --- |
| `MEDIA_WATCH_PORT` | 根 Compose | 无 | 必填. 宿主机 TCP 端口, 映射到播放器容器 `8080`. |
| `MEDIA_DIR` | Compose | 无 | 必填. 宿主机媒体目录, 必须存在并可由 Docker daemon 访问. 只读挂载到 `/media`. |
| `MEDIA_FOLDER_ID` | media_watch | 无 | 必填. 该挂载目录在 PostgreSQL 中对应的 folder ID. 长度为 1 到 64 个 ASCII 字母, 数字, `_` 或 `-`. |
| `FOLDER_IDS` | `path`, `media`, `qb` | 无 | 非空 JSON 对象, 将 folder ID 映射到工具运行主机上的绝对路径. |
| `VIEW_WATCH_PORT` | Compose | `56082` | view_watch 宿主机 TCP 端口, 映射到 Nginx `8080`. |

服务只使用 `MEDIA_DIR` 和单个 `MEDIA_FOLDER_ID`. 工具可通过 `FOLDER_IDS`
使用多个目录. 如果两者指向同一目录, 对应的 folder ID 和根路径必须一致.
Compose 使用 `create_host_path: false`, 不会替用户创建媒体目录.

```env
FOLDER_IDS='{"qb":"/srv/videos","archive":"/srv/archive/anime"}'
```

## PostgreSQL

| 变量 | 使用方 | 默认值 | 说明 |
| --- | --- | --- | --- |
| `PG_HOST` | 两个服务和 PostgreSQL 工具 | 无 | 数据库主机名或 IP. 必须能从容器和运行工具的主机访问. |
| `PG_PORT` | Compose 和 PostgreSQL 工具 | Compose 必填; 工具使用驱动默认端口 `5432` | TCP 端口, 范围 `1..65535`. |
| `PG_USER` | 两个服务和 PostgreSQL 工具 | 无 | 数据库登录用户. |
| `PG_PASSWORD` | 两个服务和 PostgreSQL 工具 | 无 | 数据库密码. |
| `PG_DB` | 两个服务和 PostgreSQL 工具 | 无 | 连接的数据库名称. |
| `PGRST_DB_SCHEMAS` | Compose 中的 PostgREST | `public` | 逗号分隔的 schema 名称. |
| `PGRST_DB_ANON_ROLE` | Compose 中的 PostgREST | `watch_user` | PostgREST 请求使用的匿名数据库角色. |

PostgreSQL 工具连接使用 `NoTls`. `ods2pg` 也支持命令行连接选项,
其优先级高于进程环境变量和 `.env`. 服务的数据库 schema 必须由部署环境准备,
服务不会自动创建表或视图.

使用共享数据库账号会扩大权限范围. 应审核账号及其继承权限, 并仅授予所需操作.
不得将数据库管理员账号用作 PostgREST 匿名角色. 权限要求见
[服务部署指南](service-deployment.md#数据库权限).

## media_watch

| 变量 | 默认值 | 有效范围或说明 |
| --- | --- | --- |
| `MEDIA_WATCH_MAX_PROCESSES` | `2` | 整数 `2..16`, 媒体子进程总预算. |
| `MEDIA_WATCH_STARTUP_TIMEOUT_SECONDS` | `90` | 整数秒 `10..600`. |
| `MEDIA_WATCH_DANMAKU_ENABLED` | `true` | `true` 或 `false`, 弹幕初始可见状态. |
| `MEDIA_WATCH_DANMAKU_FONT_SIZE` | `28` | 有限数字 `12..72`, CSS 像素. |
| `MEDIA_WATCH_DANMAKU_OUTLINE_WIDTH` | `1.5` | 有限数字 `0..6`. |
| `MEDIA_WATCH_DANMAKU_OPACITY` | `0.9` | 有限数字 `0.1..1`. |
| `MEDIA_WATCH_DANMAKU_DISPLAY_AREA_PERCENT` | `75` | 有限数字 `10..100`, 画面高度百分比. |
| `MEDIA_WATCH_DANMAKU_TIME_OFFSET_SECONDS` | `0` | 有限数字 `-120..120`. |

服务根据进程可用 CPU 并行度设置媒体生成线程. 页面使用深色主题.
Dandanplay 凭据仅在使用在线识别或弹幕获取功能时需要:
`ANIME_TOOL_APPID`, `ANIME_TOOL_APPSECRET`.

## 命令行工具和 API

| 变量 | 默认值 | 使用方和说明 |
| --- | --- | --- |
| `QB_URL` | 无 | `qb` 必填. qBittorrent Web API 的 HTTP 或 HTTPS 基础地址, 不含用户名和密码. |
| `QB_PORT` | 无 | 可选. 覆盖 `QB_URL` 中的端口, 范围 `1..65535`. |
| `QB_USERNAME` | 无 | `qb` 登录用户名. |
| `QB_PASSWORD` | 无 | `qb` 登录密码. |
| `ANIME_TOOL_CACHE_DIR` | 无 | Dandanplay 文件缓存和 `render-ass` 使用的缓存目录. |
| `ANIME_TOOL_APPID` | 无 | Dandanplay AppID. 在线 API 操作需要. |
| `ANIME_TOOL_APPSECRET` | 无 | Dandanplay AppSecret. 在线 API 操作需要. |
| `BANGUMI_API_BASE` | `https://api.bgm.tv` | Bangumi 同步工具的 HTTP 或 HTTPS API 基础地址. |
| `DANDANPLAY_API_BASE` | `https://api.dandanplay.net` | Dandanplay 数据库同步工具及 media_watch 在线操作的 API 基础地址. |
| `MIKAN_RSS_BASE` | `https://mikanani.me/RSS/Bangumi` | `mikan` 使用的 RSS 地址. |
| `REQUEST_TIMEOUT` | `15` | 正整数秒, HTTP 请求超时. |
| `REQUEST_DELAY` | `0.2` | 有限非负秒数, 同步工具相邻请求的间隔. |
| `XDG_CONFIG_HOME` | 系统配置目录 | 全局配置根目录. Dandanplay 工具读取其下的 `anime-tool/config.json`. |

Dandanplay 工具的优先级为命令行选项, 进程环境变量, JSON 配置文件.
`ddp-anime`, `ddp-danmaku`, `ddp-match` 和 `render-ass` 的缓存 API 地址固定,
不读取 `DANDANPLAY_API_BASE`. `bgm-pkg` 使用命令行参数指定 API 地址和超时.

## kg-play 和前端开发

| 变量 | 默认值 | 使用方和范围 |
| --- | --- | --- |
| `KG_PLAY_MPV` | `mpv` | MPV 可执行文件名或路径. |
| `KG_PLAY_FONT` | `sans-serif` | 弹幕字体. |
| `KG_PLAY_FONT_SIZE` | `24` | 有限数字 `8..60`. |
| `KG_PLAY_ALPHA` | `0.7` | 有限数字 `0.05..1`. |
| `KG_PLAY_BORDER` | `1` | 有限数字 `0..8`. |
| `KG_PLAY_OFFSET` | `0` | 有限数字 `-600..600` 秒. |
| `KG_PLAY_SPEED` | `1` | 有限数字 `0.5..3`. |
| `KG_PLAY_DENSITY` | `1` | 有限数字 `0.1..1`. |
| `KG_PLAY_BOLD` | `false` | 布尔值, 接受 `true/false`, `1/0`, `yes/no`. |
| `KG_PLAY_VISIBLE` | `true` | 同上, 弹幕初始可见状态. |
| `WATCH_DEV_REST` | `http://127.0.0.1:3000` | view_watch 开发服务器的 PostgREST 代理地址. |

`kg-play` 的命令行选项优先于环境变量. `WATCH_DEV_REST` 由 Vite 开发进程读取,
不会自动从仓库根目录 `.env` 加载, 也不会写入生产构建.
