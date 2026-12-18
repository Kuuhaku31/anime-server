
# 动画 ID 列表与关联视图

`public.ids` 是按默认顺序保存的 Bangumi 动画列表. `public.view_ids` 为每个列表记录
提供一行关联信息, 供 `/ids` 页面和批量同步工具使用. 页面可保存整体顺序,
并编辑动画的颜色与分类; 其他关联字段保持只读.

## public.ids

字段顺序固定为 `index`, `bgm_ani_id`.

| 字段 | PostgreSQL 类型 | 约束 | 说明 |
| --- | --- | --- | --- |
| `index` | `integer` | `GENERATED ALWAYS AS IDENTITY PRIMARY KEY` | 当前列表的顺序主键 |
| `bgm_ani_id` | `integer` | `NOT NULL`, `> 0` | 允许重复的 Bangumi 动画 ID |

`bgm_ani_id` 只有普通索引, 不设置唯一约束或元数据外键. 可以先导入 ID, 再同步
尚不存在的 Bangumi 数据. 不同 `index` 可以保存相同的动画 ID.

`index` 不是跨导入或重排稳定的外部标识. `set-ids` 使用事务内
`TRUNCATE public.ids RESTART IDENTITY`, 随后按文本顺序 COPY `bgm_ani_id`.
每次覆盖后从 1 重新编号, 重复行不合并. 导入失败时数据和序列重置一起回滚.

```sh
cargo run --locked --bin set-ids -- ids.txt
```

输入文件每行一个正整数, 忽略空行和以 `#` 开头的注释. 不接受旧的多列 ID 格式.
空文件会清空列表. 覆盖会持有独占表锁, 其他查询或写入可能等待本次事务完成.

## 保存默认顺序

[`ids-order.sql`](../../servers/view_watch/database/ids-order.sql) 安装
`public.save_ids_order(expected_ids jsonb, ordered_indexes integer[]) RETURNS integer`.

`expected_ids` 是按旧 `index` 升序排列的完整 `[index, bgm_ani_id]` 二元组数组;
`ordered_indexes` 是按目标顺序排列的全部旧 `index`. 必须包含每条记录且仅一次,
不能只提交某页或筛选结果, 也不能通过此接口增加, 删除或替换动画 ID.

函数先获取 `ids` 独占锁, 核对当前数据库与旧快照完全相同, 再验证索引排列.
快照过期返回 HTTP 409, 排列重复, 遗漏或包含未知索引时返回 HTTP 400.
校验通过后在同一事务内执行 `TRUNCATE ... RESTART IDENTITY`, 按目标顺序重新插入
原有 `bgm_ani_id`, 返回重建的行数. 新 `index` 从 1 连续编号, 重复动画 ID 完整保留.
失败会回滚数据和 identity 重置; 不修改任何动画元数据或观看记录.

网页仅获得该函数的 EXECUTE, 不获得 `ids` 表的直接读写权限.
函数使用固定的 `search_path` 和 `SECURITY DEFINER`, 必须由 `ids` 表所有者安装.
安装脚本撤销 PUBLIC 的默认 EXECUTE, 随后由授权脚本仅授予网页角色.
不要添加依赖旧 `index` 长期稳定的外键或外部引用; 未知依赖不会被级联删除.

## 保存动画样式

[`bangumi-anime-style.sql`](../../servers/view_watch/database/bangumi-anime-style.sql) 安装
`public.save_bangumi_anime_style(target_bgm_ani_id integer, expected_color integer,
expected_class text, new_color integer, new_class text) RETURNS jsonb`.

`expected_color` 和 `expected_class` 是开始编辑时的完整旧值, 必须包含 NULL.
函数锁定指定的已有 `bangumi_anime` 行, 使用 NULL 安全比较核对旧值,
再只更新 `color` 和 `class`. 不创建缺失的动画, 不改写 `update_at`,
不修改 `ids` 或默认排列. 结果为包含 `bgm_ani_id`, `color`, `class` 的 JSON 对象.

颜色必须为 NULL 或 `0..16777215` 的 RGB 整数. 分类去除首尾空白,
空字符串转为 NULL. 非法颜色或 ID 返回 HTTP 400, 缺少动画元数据返回 HTTP 404,
旧值过期返回 HTTP 409. 失败时不部分保存字段.
两个字段按动画共享, 与 `ids.index` 无关, 重复行不会产生多份样式.

网页只获得该函数的 EXECUTE, 不获得 `bangumi_anime` 的直接 UPDATE.
函数使用固定的 `search_path` 和 `SECURITY DEFINER`, 安装时撤销 PUBLIC 的执行权限.
Nginx 只开放 `/rest/rpc/save_bangumi_anime_style` 的 POST, 不开放动画表端点.

## public.view_ids

下表 18 个字段的顺序同时用于视图 SQL, PostgREST `select` 和前端表格,
不按来源重新分组排序. 前端在末尾另有不属于视图字段的操作列.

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
| `color` | `integer` | 动画的可空 24 位 RGB 行背景色 |
| `class` | `text` | 动画的可空用户分类 |

关联字段缺失时返回 SQL NULL, 四个计数字段始终非空且缺失时返回 0. 计数来自本地
数据库记录, 不是外部 API 声明的集数. 各来源独立聚合, 不会因多个订阅与动画的
交叉连接而重复计数. 同一动画在 `ids` 出现多次时, 每个 `index` 保留独立一行.
这类重复行的 `color` 和 `class` 始终来自同一条 `bangumi_anime`.
没有动画元数据时这两个字段为 NULL, 页面禁止编辑并提示先同步元数据;
`bgm_ani_update_at` 的 NULL 可区分缺少动画与已有动画尚未设置样式.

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

有序 IDs 迁移完成后安装 `ids-order.sql`, 并在首次扩展样式时安装
`bangumi-anime-style.sql`, 最后运行 [`grants.sql`](../../servers/view_watch/database/grants.sql).
样式迁移只接受原 10 列动画表和 16 列视图, 在末尾追加字段,
保留视图对象, 前 16 列的类型和原有授权. 再次运行或遇到自定义结构会拒绝执行.
已有 identity 结构时不要重复运行一次性 `ids.sql`; 已有样式字段时也不要重复运行样式迁移.
`watch_user` 获得 `view_ids` 的 SELECT 和两个受限函数的 EXECUTE,
不获得 `ids` 的直接查询或写入权限, 也不获得动画表直接 UPDATE.
Nginx 仅代理 `/rest/view_ids` 的 GET/HEAD, `/rest/rpc/save_ids_order` 和
`/rest/rpc/save_bangumi_anime_style` 的 POST, 不开放表写入或任意 RPC.
迁移及授权提交后通知 PostgREST 重新加载 schema.
