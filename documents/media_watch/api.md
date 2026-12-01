# media_watch HTTP API

浏览器和 API 使用同源地址. 服务通过进程环境读取配置, 不向 API 返回数据库凭据.
请求体和响应均为 JSON, 除特别说明外.

## 配置与媒体

### `GET /api/config`

返回深色主题默认值和弹幕显示默认值.

### `GET /api/media`

返回 `MEDIA_FOLDER_ID` 下已索引的媒体. 每项包含 64 位小写十六进制 `file_id`,
`/media/<related_path>` 路径, 索引文件大小, 播放配置, 可空的 `episode_id`,
番剧标题, 集数和剧集标题. 本地 Dandanplay 元数据缺失时标题字段为空.
该接口不扫描或探测媒体.

### `PUT /api/media/{file_id}/episode`

设置或清除剧集 ID:

```json
{"episode_id": 123}
```

清除时传 `{"episode_id": null}`. 字段必填, 值须为正的 JavaScript 安全整数或
`null`. 成功返回 `204`; 请求无效返回 `400`, 内容 ID 不存在或不属于授权目录返回
`404`. 该关联按 SHA-256 内容共享.

若数据库对 `ddp_epi_id` 设置了剧集外键, 目标 ID 必须已存在于本地剧集表.

### `POST /api/media/{file_id}/identify`

请求体须指定当前授权目录中的一个路径:

```json
{"path": "/media/series/episode.mkv"}
```

服务使用文件名, 已索引的前 16 MiB MD5 和大小调用 Dandanplay `hashOnly` 匹配.
唯一精确匹配时返回 `{"episode_id": 123}` 并保存 ID.
无匹配时返回 `{"episode_id": null}`, 保留已有 ID.
请求失败或响应无效也不会修改已有 ID.

若关联或路径在请求期间发生变化, 返回 `409`.
此操作需要 `ANIME_TOOL_APPID` 和 `ANIME_TOOL_APPSECRET`,
不会下载本地剧集元数据或弹幕. 数据库存在剧集外键时, 匹配到的 ID 必须先存在于剧集表.

### `POST /api/media/{file_id}/anime/refresh`

刷新媒体当前已保存剧集 ID 所属的完整番剧数据包. 不需要请求体;
不会使用页面中尚未保存的编辑值.
内容 ID 不存在或不属于授权目录返回 `404`, ID 无效或未设置返回 `422`.

服务使用本地剧集记录中的 `ddp_ani_id`; 若记录不存在, 以
`ddp_epi_id / 10000` 推导动画 ID. 获取新番剧包后, 核对动画 ID 及目标剧集是否包含在包中,
再将动画和剧集写入同一个事务. API 未返回的剧集记录保留.
操作不改媒体关联, 播放配置或弹幕.

成功响应示例: `{"anime_id":18319,"episode_count":12}`.
配置, 上游, 校验或数据库写入错误返回 `422` 并记录日志;
失败事务不会修改数据库中的已有数据. 浏览器随后重新加载媒体列表.

## 媒体索引和播放配置

### `POST /api/media/index-task`

启动当前挂载目录的后台扫描和哈希任务, 不需要请求体.
返回 `202` 和任务快照. 同一服务进程只允许一个任务运行;
已有任务时返回 `409` 和现有快照.
任务写入权限见[数据库契约](database.md).

### `GET /api/media/index-task`

返回当前或最近完成的任务快照. 当前进程尚未接收任务时返回 `204`.
快照包括阶段, 当前路径和目录 ID, 起止 Unix 时间, 计数器, 读取字节数和有界错误列表.
服务重启后任务快照不保留.

### `DELETE /api/media/index-task/{task_id}`

请求取消并返回任务快照. 未知 ID 返回 `404`.
取消在目录遍历和哈希处理的检查点生效. 已提交的路径同步保留,
未提交的事务回滚.

### `GET /api/media/{file_id}/metadata`

按稳定路径顺序查找该 SHA-256 对应的文件副本, 验证文件和大小后返回媒体信息及保存的流配置:

```json
{
  "metadata": {
    "duration": 120.5,
    "format": "matroska,webm",
    "video_streams": [],
    "audio_streams": [],
    "subtitle_streams": []
  },
  "configs": {
    "position": 32.5,
    "video_stream_index": 0,
    "audio_stream_index": 1,
    "subtitle_stream_index": null
  }
}
```

### `PUT /api/media/configs`

为当前已索引路径原子更新播放位置和三个流选择:

```json
{
  "path": "/media/series/episode.mkv",
  "configs": {
    "position": 32.5,
    "video_stream_index": 0,
    "audio_stream_index": 1,
    "subtitle_stream_index": null
  }
}
```

更新不会修改剧集关联或索引字段. 非法数值会被拒绝.

## 弹幕

### `GET /api/danmaku/{episode_id}`

按出现时间和弹幕 ID 查询 PostgreSQL 中该剧集的弹幕并返回 JSON 数组.
空结果返回 `[]`. 该查询不调用 Dandanplay, 也不读取本地 JSON 缓存.
每项包含 `time`, `mode`, `color`, `sender`, `comment_id` 和 `content`;
`comment_id` 使用文本保留大整数. 服务通过 `anime-tool-library` 的共享加载函数读取
数据, 并在线程池执行同步 PostgreSQL 查询.

### `POST /api/danmaku/{episode_id}/refresh`

在线获取并保存该剧集弹幕, 不需要请求体. `episode_id` 必须为正的 JavaScript 安全整数,
且须关联到 `MEDIA_FOLDER_ID` 中的已索引媒体. ID 无效返回 `400`,
没有符合条件的媒体关联返回 `404`.

服务使用 `ANIME_TOOL_APPID`, `ANIME_TOOL_APPSECRET`, `DANDANPLAY_API_BASE`
和 `REQUEST_TIMEOUT` 获取响应并在一个事务中 upsert `(ddp_epi_id, cid)`.
同一响应中重复的 `cid` 保留首次出现的记录. 任一记录写入失败时整个事务回滚.
数据库无需存在对应的本地剧集记录. 响应中未包含的弹幕记录保留;
空响应不会删除已有数据.

成功后服务重新查询数据库并返回与 GET 相同的数组.
配置, 上游, 响应解析或事务失败返回 `422` 并记录日志; 事务失败会回滚.
提交后的查询失败返回 `500`. 客户端断开连接不保证服务端任务取消.

## HLS 缓存和播放

### `GET /api/cache`

返回 `{"entries":[...]}` 缓存快照及解析到的源路径. 批量解析只读取 PostgreSQL.

### `POST /api/cache`

根据路径和流选择创建或复用缓存, 不改变当前播放器选择:

```json
{
  "path": "/media/series/episode.mkv",
  "video_stream_index": 0,
  "audio_stream_index": 1,
  "subtitle_stream_index": null
}
```

音频和字幕字段可省略以继承已保存偏好, 也可显式传 `null` 关闭相应流.

### `GET /api/cache/{handle_id}`

返回一个缓存快照, 不启动生成任务.

### `POST /api/cache/{handle_id}/retry`

重新校验媒体来源并显式恢复或重试缓存生成.

### `POST /api/cache/{handle_id}/priority`

提升该缓存的播放生成优先级并返回快照. 不需要请求体.
`ready` 或未完成的 `loading` 缓存会以相同身份恢复生成;
失败缓存仍须通过 Retry 操作. 已完成缓存不占用生成任务队列.

浏览器在开始或恢复播放前调用此接口. 服务结束并回收当前编码进程后运行优先任务.
已发布分片保持可用; 被让出的任务保留队列顺序并在优先任务完成, 失败或删除后恢复.
GET 和 HLS 资源请求只读取状态.

### `POST /api/cache/{handle_id}/pause`

暂停运行或排队中的生成, 等待编码进程退出并释放队列.
返回 `ready` 快照; 若生成同时完成则返回 `completed`.
已发布播放列表和分片保留. 暂停任务不会自动进入生成队列,
需要 Retry, 新的缓存请求或播放优先级操作恢复.
缓存已处于 `ready`, `failed` 或 `completed` 时不作更改.
正在切换状态时返回 `409`, 未知句柄返回 `404`.

### `DELETE /api/cache/{handle_id}`

停止该缓存的写入进程并删除缓存目录. 正在使用相同缓存的其他浏览器会受影响.

### `GET /playback/{handle_id}/{asset_name}`

提供已存在缓存中的允许访问的 HLS 播放列表或分片, 不会创建或恢复缓存.

## 健康检查与访问控制

### `GET /health`

HTTP 服务可用时返回 `{"status":"ok"}`.

API 没有内置认证. 应通过可信反向代理保护整个站点, 尤其是媒体索引,
剧集 ID 写入和在线弹幕刷新接口. 这些接口可读取挂载文件, 使用服务端 API 凭据
并修改 PostgreSQL 数据.
