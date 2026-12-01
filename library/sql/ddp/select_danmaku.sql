-- library/sql/ddp/select_danmaku.sql
-- 按出现时间和弹幕 ID 稳定读取可渲染弹幕.
SELECT appear_time,
       mode::integer AS mode,
       color,
       user_id::text AS sender_id,
       cid AS comment_id,
       content
FROM public.dandanplay_danmaku
WHERE ddp_epi_id = $1
  AND appear_time IS NOT NULL
ORDER BY appear_time, cid;
