
-- src/kg/sql/qb/upsert_logical_paths.sql
-- 更新 qBittorrent 成功访问文件的逻辑路径元数据.
INSERT INTO public.path (
    folder_id, related_path, file_size, edited_time, created_time, update_time
)
SELECT DISTINCT ON (folder_id, related_path)
    folder_id, related_path, file_size, edited_time, created_time, CURRENT_TIMESTAMP
FROM UNNEST(
    $1::TEXT[], $2::TEXT[], $3::BIGINT[],
    $4::TIMESTAMPTZ[], $5::TIMESTAMPTZ[]
) AS input(folder_id, related_path, file_size, edited_time, created_time)
ORDER BY folder_id, related_path
ON CONFLICT (folder_id, related_path) DO UPDATE SET
    file_size = EXCLUDED.file_size,
    edited_time = EXCLUDED.edited_time,
    created_time = EXCLUDED.created_time,
    update_time = CURRENT_TIMESTAMP
