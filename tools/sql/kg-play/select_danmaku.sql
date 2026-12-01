
-- tools/sql/kg-play/select_danmaku.sql
-- 按出现时间和弹幕 ID 读取指定剧集的 PostgreSQL 弹幕.

SELECT appear_time, mode, color, content
FROM public.dandanplay_danmaku
WHERE ddp_epi_id = $1
ORDER BY appear_time NULLS LAST, cid;
