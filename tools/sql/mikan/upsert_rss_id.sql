
-- tools/sql/mikan/upsert_rss_id.sql
-- 插入 RSS 订阅, 可选更新其 Bangumi 动画关联.
INSERT INTO public.mikan_rss (rss_id, bgm_ani_id, update_datetime)
VALUES ($1, $2, CURRENT_TIMESTAMP)
ON CONFLICT (rss_id) DO UPDATE
SET bgm_ani_id = COALESCE(EXCLUDED.bgm_ani_id, public.mikan_rss.bgm_ani_id)
