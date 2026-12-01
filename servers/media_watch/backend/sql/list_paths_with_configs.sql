
-- servers/media_watch/backend/sql/list_paths_with_configs.sql
-- 列出授权目录中的媒体路径, 播放配置和剧集信息, $1 为 folder ID.

SELECT encode(mf.file_sha256, 'hex') AS file_id, p.folder_id, p.related_path,
       p.file_size, mf.watch_position, mf.video_stream_index,
       mf.audio_stream_index, mf.subtitle_stream_index,
       CASE WHEN mf.ddp_epi_id > 0 THEN mf.ddp_epi_id ELSE NULL END AS episode_id,
       da.title AS anime_title, de.ep AS episode_number, de.title AS episode_title
FROM public.path AS p
JOIN public.path_file AS pf
  ON pf.folder_id = p.folder_id AND pf.related_path = p.related_path
JOIN public.media_file AS mf ON mf.file_sha256 = pf.file_sha256
LEFT JOIN public.dandanplay_episode AS de ON de.ddp_epi_id = mf.ddp_epi_id
LEFT JOIN public.dandanplay_anime AS da ON da.ddp_ani_id = de.ddp_ani_id
WHERE p.folder_id = $1
  AND lower(p.related_path) ~
    '\.(mp4|mkv|avi|mov|m4v|webm|ts|m2ts|mts|wmv|flv|mpg|mpeg|vob|ogv|3gp)$'
ORDER BY p.folder_id COLLATE "C", p.related_path COLLATE "C";
