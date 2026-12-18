
# 动画 ID 列表与关联视图

`public.ids` 是按导入顺序保存的 Bangumi 动画列表. `public.view_ids` 为每个列表记录
提供一行关联信息, 供只读 `/ids` 页面和批量同步工具使用.

## public.ids

字段顺序固定为 `index`, `bgm_ani_id`.

| 字段 | PostgreSQL 类型 | 约束 | 说明 |
| --- | --- | --- | --- |
| `index` | `integer` | `GENERATED ALWAYS AS IDENTITY PRIMARY KEY` | 当前列表的顺序主键 |
| `bgm_ani_id` | `integer` | `NOT NULL`, `> 0` | 允许重复的 Bangumi 动画 ID |

`bgm_ani_id` 只有普通索引, 不设置唯一约束或元数据外键. 可以先导入 ID, 再同步
尚不存在的 Bangumi 数据. 不同 `index` 可以保存相同的动画 ID.

`index` 不是跨导入稳定的外部标识. `set-ids` 使用事务内
`TRUNCATE public.ids RESTART IDENTITY`, 随后按文本顺序 COPY `bgm_ani_id`.
每次覆盖后从 1 重新编号, 重复行不合并. 导入失败时数据和序列重置一起回滚.

```sh
cargo run --locked --bin set-ids -- ids.txt
```

输入文件每行一个正整数, 忽略空行和以 `#` 开头的注释. 不接受旧的多列 ID 格式.
空文件会清空列表. 覆盖会持有独占表锁, 其他查询或写入可能等待本次事务完成.

## public.view_ids

下表顺序同时用于视图 SQL, PostgREST `select` 和前端表格, 不按来源重新分组排序.

| 字段 | PostgreSQL 类型 | 说明 |
| --- | --- | --- |
| `index` | `integer` | 当前列表的顺序主键 |
| `bgm_ani_id` | `integer` | 允许重复的 Bangumi 动画 ID |
| `ddp_ani_id` | `bigint` | 最小的关联 Dandanplay 动画 ID |
| `mikan_rss_id` | `integer` | 最小的关联 Mikan RSS ID |
| `bgm_ani_title` | `text` | Bangumi 原标题 |
| `bgm_ani_title_cn` | `text` | Bangumi 中文标题 |
| `bgm_ani_airdate` | `date` | Bangumi 放送日期 |
| `bgm_episode_count` | `bigint` | 本地 Bangumi 剧集记录数 |
| `ddp_ani_title` | `text` | 代表 Dandanplay 动画标题 |
| `ddp_episode_count` | `bigint` | 所有关联 Dandanplay 动画的本地剧集总数 |
| `mikan_rss_title` | `text` | 代表 Mikan RSS 标题 |
| `bgm_ani_update_at` | `timestamptz` | Bangumi 最近同步时间 |
| `ddp_ani_update_at` | `timestamptz` | 代表 Dandanplay 动画最近同步时间 |
| `mikan_rss_update_at` | `timestamptz` | 代表 Mikan RSS 最近同步时间 |
| `ddp_anime_count` | `bigint` | 全部 Dandanplay 动画关联数 |
| `mikan_rss_count` | `bigint` | 全部 Mikan RSS 关联数 |

关联字段缺失时返回 SQL NULL, 四个计数字段始终非空且缺失时返回 0. 计数来自本地
数据库记录, 不是外部 API 声明的集数. 各来源独立聚合, 不会因多个订阅与动画的
交叉连接而重复计数. 同一动画在 `ids` 出现多次时, 每个 `index` 保留独立一行.

代表记录始终取最小 ID, 不根据更新时间或标题是否为空改选其他记录.
视图不保证自然行顺序, 调用方应显式使用 `ORDER BY index`.

`bgm` 继续从 `ids` 读取去重的 Bangumi ID. 无位置参数的 `mikan` 和 `ddp` 继续从
`view_ids` 读取标量 ID, 因此只同步每类关联的代表记录. 如需其他关联, 可显式使用
`mikan <mikan-rss-id>` 或 `ddp-pkg` 同步指定动画. 关联计数可帮助发现未展示的记录.

## 迁移与权限

[`ids.sql`](../../servers/view_watch/database/ids.sql) 是从旧单列 `ids` 和原 `view_ids`
执行的一次性事务迁移. 运行前必须完整备份数据库, 方法见
[部署指南](../service-deployment.md#ids-迁移前完整备份).

为了让 `index` 成为首列, 脚本重建 `ids`, 保留全部原有 ID, 并重新绑定
`view_watch_episode` 的表依赖. 观看视图定义, 所有者和已有授权保持不变.
旧表未保存输入顺序, 首次迁移按 `bgm_ani_id` 排序分配编号; 后续导入按文本顺序编号.

脚本遇到已迁移结构, 非正 ID, 非预期所有者, 显式授权或自定义表设置时会拒绝执行.
它不使用 `CASCADE`; 未知依赖会导致事务失败, 不会被自动删除. 执行账号需要拥有
相关表和视图. 不要把此一次性脚本加入服务启动流程或重复运行.

迁移后运行 [`grants.sql`](../../servers/view_watch/database/grants.sql).
`watch_user` 仅获得 `view_ids` 的 SELECT, 不获得 `ids` 的查询或写入权限.
Nginx 仅代理 `/rest/view_ids` 的 GET/HEAD, 不暴露 `/rest/ids`.
迁移及授权提交后通知 PostgREST 重新加载 schema.
