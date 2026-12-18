
-- tools/sql/set-ids/clear_ids.sql
-- 原子清空 PostgreSQL 动画 ID 表并从 1 重置编号, 失败时数据和序列一起回滚.

TRUNCATE TABLE public.ids RESTART IDENTITY;
