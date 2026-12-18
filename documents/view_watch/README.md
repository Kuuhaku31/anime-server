# view_watch

`view_watch` 是静态网页, 通过同源 PostgREST 查询 PostgreSQL 视图,
管理剧集关联和观看记录. 浏览器不直接连接 PostgreSQL,
项目不包含自定义后端 API.

部署和数据库权限见[服务部署指南](../service-deployment.md).
PostgREST 角色配置见 [`servers/view_watch/database/grants.sql`](../../servers/view_watch/database/grants.sql).

## 页面

- `/`: 按文件和种子浏览视图记录, 搜索和筛选数据, 更新文件的 `ddp_epi_id`.
- `/episodes`: 按 Bangumi 剧集浏览放送和观看状态, 管理观看时间和评分.
- `/ids`: 只读显示有序动画 ID 列表, 代表关联信息, 更新时间和各来源记录数.
- 查询, 分页和排序由 PostgREST 在数据库端执行.

详细交互见[页面使用说明](ui.md).
IDs 视图列顺序和统计语义见[数据库契约](../tools/ids-schema.md).
环境变量和联合部署方式见[配置与部署](../service-deployment.md).
