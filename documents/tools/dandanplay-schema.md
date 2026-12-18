# Dandanplay 数据表

本文说明 PostgreSQL 中 Dandanplay 动画, 剧集, 弹幕及媒体关联字段的当前结构.

## `public.dandanplay_anime`

| 字段 | 类型 | 可空 | 说明 |
| --- | --- | --- | --- |
| `ddp_ani_id` | `bigint` | 否 | 主键, 非负动画 ID. |
| `bgm_ani_id` | `bigint` | 是 | 可选的 Bangumi 动画 ID, 不设置外键. |
| `title` | `text` | 是 | Dandanplay 动画标题. |
| `intro` | `text` | 是 | 简介. |
| `summary` | `text` | 是 | 简要描述. |
| `episode_count` | `integer` | 是 | 剧集数量, 非负. |
| `image_url` | `text` | 是 | 动画图片地址. |
| `update_at` | `timestamptz` | 否 | 最近一次成功同步时间. |

## `public.dandanplay_episode`

| 字段 | 类型 | 可空 | 说明 |
| --- | --- | --- | --- |
| `ddp_epi_id` | `bigint` | 否 | 主键, 非负剧集 ID. |
| `ddp_ani_id` | `bigint` | 否 | 所属动画, 引用 `dandanplay_anime`. |
| `title` | `text` | 是 | 剧集标题. |
| `ep` | `text` | 是 | 剧集序号, 可包含字母. |
| `airdate` | `timestamp without time zone` | 是 | Dandanplay 返回的当地时间. |
| `update_at` | `timestamptz` | 否 | 最近一次成功同步时间. |

索引 `(ddp_ani_id, ep)` 用于按动画和集数查询. `ep` 不要求唯一.

## `media_file.ddp_epi_id`

`media_file.ddp_epi_id` 使用 `bigint`, 可为空, 为正剧集 ID 或 `-1`.
该字段不设置指向 `dandanplay_episode` 的外键, 允许记录先于本地剧集元数据存在.
`ids` 表保存 Bangumi 动画 ID; Dandanplay 动画 ID 从 `view_ids.ddp_ani_id`
获取, 并通过 `dandanplay_anime.bgm_ani_id` 关联.

## `public.dandanplay_danmaku`

每行保存一条弹幕, 数据源为 Dandanplay 单集评论 API.
复合主键为 `(ddp_epi_id, cid)`.

| 字段 | 类型 | 可空 | 说明 |
| --- | --- | --- | --- |
| `ddp_epi_id` | `bigint` | 否 | 弹幕所属剧集 ID, 不设置剧集外键. |
| `cid` | `bigint` | 否 | Dandanplay 弹幕 ID, 非负. |
| `appear_time` | `double precision` | 是 | 出现秒数, 不得为负. |
| `mode` | `smallint` | 否 | 弹幕模式, 当前允许 `1`, `4`, `5`. |
| `color` | `integer` | 否 | RGB 整数, 范围 `0..16777215`. |
| `user_id` | `text` | 是 | 用户 ID 文本. |
| `content` | `text` | 是 | 弹幕正文. |
| `raw_p` | `text` | 是 | Dandanplay 原始 `p` 参数. |
| `update_at` | `timestamptz` | 否 | 最近一次同步时间. |

时间线索引为 `(ddp_epi_id, appear_time, cid)`.
弹幕记录不依赖本地剧集数据; 删除剧集元数据不会删除弹幕.

## 同步行为

- `ddp` 根据 `public.view_ids.ddp_ani_id` 同步动画及剧集.
  同一 Bangumi ID 的多个关联只取最小 Dandanplay ID, 其他关联反映在 `ddp_anime_count`.
- `ddp-pkg` 同步指定动画的动画信息和剧集.
- `ddp-danmaku-db` 获取单集弹幕并按 `(ddp_epi_id, cid)` upsert.
- 单次响应中的重复 `cid` 保留首次出现的记录. 任一记录写入失败时整个事务回滚.
- 重复记录更新现有解析字段和 `update_at`; API 未返回的剧集和弹幕记录保留.
- 所有同步写入使用事务, 不自动创建表或修改数据库约束.

媒体服务使用同一共享库刷新单集番剧信息和在线弹幕.
服务权限与操作边界见[media_watch 数据库契约](../media_watch/database.md).
数据库弹幕读取由 `anime-tool-library` 的 `DanmakuComment` 模型和
`load_danmaku` 函数统一处理; 查询定义见 `library/sql/ddp/select_danmaku.sql`.
