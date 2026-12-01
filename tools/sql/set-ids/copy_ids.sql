
-- tools/sql/set-ids/copy_ids.sql
-- 从标准输入批量写入 PostgreSQL 动画 ID 表.

COPY public.ids (bgm_ani_id) FROM STDIN;
