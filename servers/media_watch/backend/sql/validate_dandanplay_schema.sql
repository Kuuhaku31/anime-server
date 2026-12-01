
-- servers/media_watch/backend/sql/validate_dandanplay_schema.sql
-- 只读验证 Dandanplay 剧集和动画元数据字段, 不读取记录或修改共享表结构.

SELECT de.ddp_epi_id, de.ddp_ani_id, de.ep, de.title, da.title
FROM public.dandanplay_episode de
LEFT JOIN public.dandanplay_anime da ON da.ddp_ani_id = de.ddp_ani_id
LIMIT 0;
