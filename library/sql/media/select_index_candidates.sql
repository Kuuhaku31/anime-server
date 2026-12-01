
-- library/sql/media/select_index_candidates.sql
-- 查找指定文件夹中需要补充哈希或媒体元数据的视频路径.
SELECT p.folder_id,
    p.related_path,
    p.file_size,
    pf.file_sha256,
    mf.pre16mib_md5,
    mf.file_size
FROM public.path AS p
LEFT JOIN public.path_file AS pf
    ON pf.folder_id = p.folder_id AND pf.related_path = p.related_path
LEFT JOIN public.media_file AS mf ON mf.file_sha256 = pf.file_sha256
WHERE p.folder_id = ANY($1::TEXT[])
  AND lower(p.related_path) ~ '\.(mp4|mkv|avi|mov|m4v|webm|ts|m2ts|mts|wmv|flv|mpg|mpeg|vob|ogv|3gp)$'
ORDER BY p.folder_id, p.related_path COLLATE "C"
