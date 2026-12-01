
-- servers/media_watch/backend/sql/danmaku.sql
-- 读取并按出现时间和 cid 稳定排序可渲染弹幕, $1 为剧集 ID.

SELECT appear_time AS time, mode::integer AS mode, color,
       COALESCE(user_id::text, '') AS sender, cid::text AS comment_id,
       COALESCE(content, '') AS content
FROM public.dandanplay_danmaku
WHERE ddp_epi_id = $1 AND appear_time IS NOT NULL
ORDER BY appear_time, cid;
