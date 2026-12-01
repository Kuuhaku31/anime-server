
-- servers/media_watch/backend/sql/identification_source.sql
-- 读取授权媒体的识别参数, $1 为 SHA-256, $2 为 folder ID, $3 为相对路径.

SELECT p.related_path, mf.pre16mib_md5, mf.file_size, mf.ddp_epi_id
FROM public.media_file mf
JOIN public.path_file pf ON pf.file_sha256 = mf.file_sha256
JOIN public.path p ON p.folder_id = pf.folder_id AND p.related_path = pf.related_path
WHERE mf.file_sha256 = $1 AND p.folder_id = $2 AND p.related_path = $3;
