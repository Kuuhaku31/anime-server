
-- src/kg/sql/media/select_unidentified.sql
-- 查找尚未识别且拥有逻辑路径的文件, 每个哈希按逻辑路径取第一条.
SELECT m.file_sha256, m.file_size, m.pre16mib_md5, p.related_path
FROM public.media_file AS m
JOIN LATERAL (
    SELECT path.related_path
    FROM public.path_file AS path_file
    JOIN public.path AS path
        ON path.folder_id = path_file.folder_id
        AND path.related_path = path_file.related_path
    WHERE path_file.file_sha256 = m.file_sha256
    ORDER BY path.folder_id COLLATE "C", path.related_path COLLATE "C"
    LIMIT 1
) AS p ON true
WHERE m.ddp_epi_id IS NULL
ORDER BY m.file_sha256
