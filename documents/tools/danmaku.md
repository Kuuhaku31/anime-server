# Dandanplay 缓存和 ASS 渲染

`ddp-anime`, `ddp-danmaku` 和 `ddp-match` 获取 Dandanplay 数据并保存原始 JSON.
`ddp-danmaku-fetch-json` 按剧集 ID 请求弹幕 API, 将原始响应正文写入指定文件,
不会经由缓存命名规则重命名输出文件.
`render-ass` 将已缓存的弹幕渲染为 ASS, 不需要访问 API.
参数和环境配置见[命令速查](bin-programs.md#bangumi-和-dandanplay).

```sh
cargo run --bin ddp-danmaku-fetch-json -- <ddp-epi-id> <output-file>
```

输出目录不存在时会自动创建. Dandanplay 认证信息使用通用 CLI 配置,
参数形式与[命令速查](bin-programs.md#配置约定)一致.

## 缓存目录

```text
<cache-dir>/
└─ dandanplay/
   ├─ anime/<anime_id>.json
   ├─ danmaku/<episode_id>.json
   └─ match/<文件前 16 MiB MD5>.json
```

缓存根目录可由 `--cache-dir`, `ANIME_TOOL_CACHE_DIR` 或全局 JSON 配置文件提供. 缓存命令默认优先使用已有缓存, `--query` 强制刷新, `--no-query` 禁止请求 API. `ddp-match` 即使使用已有缓存也需要先读取文件信息和前缀哈希.

## ASS 渲染规则

- 基准分辨率为 1920 x 1080; 用户字号乘以 1.6 后限制在 18 到 96.
- 普通弹幕从右向左滚动, 默认持续 10 秒; 顶部和底部固定弹幕持续 5 秒.
- 字符宽度按宽字符约 1 倍字号, 其他字符约 0.6 倍字号估算. 无法避免重叠时会丢弃普通滚动弹幕.
- 颜色从 `0xRRGGBB` 转换为 ASS 的 `&HBBGGRR&`; 接近黑色的弹幕使用白色描边.
- 特殊字符会转义, 时间偏移在生成 Dialogue 前应用.

播放数据库弹幕的实时控制见 [kg-play](kg-play.md).
