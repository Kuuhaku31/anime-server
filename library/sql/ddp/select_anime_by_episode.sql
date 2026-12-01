
-- library/sql/ddp/select_anime_by_episode.sql
-- 读取剧集在本地关联的动画 ID, $1 为 Dandanplay 剧集 ID.

SELECT ddp_ani_id
FROM public.dandanplay_episode
WHERE ddp_epi_id = $1;
