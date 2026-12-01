
-- servers/media_watch/backend/sql/has_episode.sql
-- 验证剧集仍被授权目录中的媒体关联, $1 为剧集 ID, $2 为 folder ID.

SELECT EXISTS (
    SELECT 1
    FROM public.media_file mf
    JOIN public.path_file pf ON pf.file_sha256 = mf.file_sha256
    JOIN public.path p ON p.folder_id = pf.folder_id AND p.related_path = pf.related_path
    WHERE mf.ddp_epi_id = $1 AND p.folder_id = $2
);
