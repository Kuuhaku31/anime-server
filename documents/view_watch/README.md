# view_watch

`view_watch` 是静态网页, 通过同源 PostgREST 查询 PostgreSQL 视图,
管理剧集关联, 观看记录和动画 ID 默认顺序. 浏览器不直接连接 PostgreSQL,
顺序保存通过数据库 RPC 完成, 不增加独立的后端服务.

部署和数据库权限见[服务部署指南](../service-deployment.md).
PostgREST 角色配置见 [`servers/view_watch/database/grants.sql`](../../servers/view_watch/database/grants.sql).

## 页面

- `/`: 按文件和种子浏览视图记录, 搜索和筛选数据, 更新文件的 `ddp_epi_id`.
- `/episodes`: 按 Bangumi 剧集浏览放送和观看状态, 管理观看时间和评分.
- `/ids`: 显示有序动画 ID 及关联信息, 支持拖动重排并保存为默认顺序.
- 查询和字段排序由 PostgREST 在数据库端执行. IDs 页对完整结果本地分页,
  以保留全部分页的重排草稿.

详细交互见[页面使用说明](ui.md).
IDs 视图列顺序和统计语义见[数据库契约](../tools/ids-schema.md).
环境变量和联合部署方式见[配置与部署](../service-deployment.md).
