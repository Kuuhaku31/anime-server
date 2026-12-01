
-- servers/media_watch/backend/sql/episode_id.sql
-- 读取授权媒体保存的剧集关联, $1 为 SHA-256, $2 为 folder ID.

SELECT mf.ddp_epi_id
FROM public.media_file mf
WHERE mf.file_sha256 = $1
  AND EXISTS (
    SELECT 1
    FROM public.path_file pf
    JOIN public.path p ON p.folder_id = pf.folder_id AND p.related_path = pf.related_path
    WHERE pf.file_sha256 = mf.file_sha256 AND p.folder_id = $2
  );
