
# Bangumi 动画和剧集表结构

`public.bangumi_anime` 保存 Bangumi 动画信息,
`public.bangumi_episode` 保存对应剧集及其动画关系.

## public.bangumi_anime

| 字段 | PostgreSQL 类型 | NULL | 默认值 | 约束或来源 |
| --- | --- | --- | --- | --- |
| `bgm_ani_id` | `integer` | 否 | 无 | 主键, `>= 0`; `subject.id` |
| `title` | `text` | 是 | NULL | `subject.name` |
| `title_cn` | `text` | 是 | NULL | `subject.name_cn` |
| `airdate` | `date` | 是 | NULL | `subject.date`, 空字符串写为 NULL |
| `summary` | `text` | 是 | NULL | `subject.summary` |
| `ep_count` | `integer` | 是 | NULL | `>= 0`; `subject.eps` |
| `object_count` | `integer` | 是 | NULL | `>= 0`; `subject.total_episodes` |
| `cover_url` | `text` | 是 | NULL | `subject.images.large` |
| `official_site` | `text` | 是 | NULL | `infobox` 中 `key = "官方网站"` 的字符串值 |
| `update_at` | `timestamptz` | 否 | `CURRENT_TIMESTAMP` | 每次同步 upsert 时刷新 |
| `color` | `integer` | 是 | NULL | 用户维护的 24 位 RGB 背景色, `0..16777215` |
| `class` | `text` | 是 | NULL | 用户维护的动画分类, 不来自 Bangumi API |

`color` 的整数表示为 `0xRRGGBB`, 不包含透明度. 例如 `#001122` 保存为 `4386`;
`0` 是黑色, 与表示默认背景的 NULL 不同. `/ids` 只用此值设置整行背景,
不改变文字颜色. `class` 是普通文本, 不解释为 CSS 类名或 HTML.
网页保存时去除分类首尾空白, 空输入保存为 NULL.

字段通过 [`bangumi-anime-style.sql`](../../servers/view_watch/database/bangumi-anime-style.sql)
在完整备份后一次性添加. 样式保存通过带旧值校验的受限 RPC 完成,
不更新 `update_at`. 同一 Bangumi ID 的重复 IDs 行共享颜色和分类,
详见 [ID 列表与样式保存](ids-schema.md#保存动画样式).

## public.bangumi_episode

| 字段 | PostgreSQL 类型 | NULL | 默认值 | 约束或来源 |
| --- | --- | --- | --- | --- |
| `bgm_epi_id` | `integer` | 否 | 无 | 主键, `>= 0`; `episode.id` |
| `bgm_ani_id` | `integer` | 否 | 无 | 外键引用动画, 删除动画时级联删除剧集 |
| `title` | `text` | 是 | NULL | `episode.name` |
| `title_cn` | `text` | 是 | NULL | `episode.name_cn` |
| `airdate` | `date` | 是 | NULL | `episode.airdate`, 空字符串写为 NULL |
| `summary` | `text` | 是 | NULL | `episode.desc` |
| `ep` | `text` | 是 | NULL | API `episode.sort` 的文本表示, 保留小数或文本 |
| `sort` | `smallint` | 是 | NULL | `>= 0`; API `episode.ep` 的整数值 |
| `duration` | `integer` | 是 | NULL | `>= 0`; `episode.duration_seconds` |
| `update_at` | `timestamptz` | 否 | `CURRENT_TIMESTAMP` | 每次同步 upsert 时刷新 |

剧集表额外有索引 `bangumi_episode_bgm_ani_id_idx (bgm_ani_id)`,
用于按动画查询剧集. 不保存 API 原始 JSON, 评分, 收藏统计, 标签或其他尺寸封面.

**特别说明: 数据库与 Bangumi API 的 ep 和 sort 不是同名映射.**
数据库 `ep` 取自 API `episode.sort`, 转为文本以保留如 `12.5` 的集数.
数据库 `sort` 取自 API `episode.ep`, 使用 `smallint`, 不做截断或四舍五入.
API `episode.ep` 为小数或超出 smallint 范围时, 当前动画报错且不写入.

## 建表 SQL

```sql
CREATE TABLE public.bangumi_anime (
    bgm_ani_id integer PRIMARY KEY,
    title text,
    title_cn text,
    airdate date,
    summary text,
    ep_count integer,
    object_count integer,
    cover_url text,
    official_site text,
    update_at timestamp with time zone NOT NULL DEFAULT CURRENT_TIMESTAMP,
    -- 用户维护的行背景色和分类, 同步接口不覆盖这两个字段.
    color integer,
    class text,
    CONSTRAINT bangumi_anime_id_positive CHECK (bgm_ani_id >= 0),
    CONSTRAINT bangumi_anime_ep_count_nonnegative
        CHECK (ep_count IS NULL OR ep_count >= 0),
    CONSTRAINT bangumi_anime_object_count_nonnegative
        CHECK (object_count IS NULL OR object_count >= 0),
    CONSTRAINT bangumi_anime_color_rgb24
        CHECK (color IS NULL OR color BETWEEN 0 AND 16777215)
);

CREATE TABLE public.bangumi_episode (
    bgm_epi_id integer PRIMARY KEY,
    bgm_ani_id integer NOT NULL,
    title text,
    title_cn text,
    airdate date,
    summary text,
    ep text,
    sort smallint,
    duration integer,
    update_at timestamp with time zone NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CONSTRAINT bangumi_episode_id_positive CHECK (bgm_epi_id >= 0),
    CONSTRAINT bangumi_episode_anime_fk
        FOREIGN KEY (bgm_ani_id)
        REFERENCES public.bangumi_anime (bgm_ani_id)
        ON DELETE CASCADE,
    CONSTRAINT bangumi_episode_sort_nonnegative
        CHECK (sort IS NULL OR sort >= 0),
    CONSTRAINT bangumi_episode_duration_nonnegative
        CHECK (duration IS NULL OR duration >= 0)
);

CREATE INDEX bangumi_episode_bgm_ani_id_idx
    ON public.bangumi_episode (bgm_ani_id);
```

## 同步行为

- `bgm` 从 `public.ids.bgm_ani_id` 读取非 NULL 且去重的动画 ID.
  列表允许重复并按 `index` 编号, 但同一动画每次批量同步只处理一次, 详见 [ID 列表](ids-schema.md).
- 每个动画独立事务, 先写动画再写剧集. 剧集 ID 缺失或无效时跳过该条目.
- 重复 ID 使用 upsert 更新数据和 `update_at`; API 未返回的剧集记录保持不变.
- 动画 upsert 显式列出同步字段, 不修改用户维护的 `color` 和 `class`.
  新动画默认没有颜色或分类; 后续同步不清空已保存样式.
- 一个动画的 API 分页完整获取后才开始写入. 该动画写入失败时整笔事务回滚,
  程序继续处理后续动画.
- Bangumi 日期按 `date` 写入. 接受 `YYYY-MM-DD` 和 `YYYY-M-D` 日期文本.
- 表由数据库管理员预先创建. `bgm` 不自动修改表结构.
