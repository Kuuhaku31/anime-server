
-- servers/media_watch/backend/sql/validate_danmaku_schema.sql
-- 只读验证弹幕读取所需字段, 不读取记录或修改共享表结构.

SELECT ddp_epi_id, cid, appear_time, mode, color, user_id, content
FROM public.dandanplay_danmaku
LIMIT 0;
