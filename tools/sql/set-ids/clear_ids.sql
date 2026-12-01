
-- tools/sql/set-ids/clear_ids.sql
-- 锁定并清空 PostgreSQL 动画 ID 表, 保留表结构和事务回滚能力.

LOCK TABLE public.ids IN EXCLUSIVE MODE;
DELETE FROM public.ids;
