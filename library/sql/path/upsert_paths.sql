
-- library/sql/path/upsert_paths.sql
-- 批量写入路径元数据并刷新全部已发现行的更新时间.
INSERT INTO public.path (
    folder_id, related_path, file_size, edited_time, created_time, update_time
)
SELECT folder_id, related_path, file_size, edited_time, created_time, CURRENT_TIMESTAMP
FROM UNNEST(
    $1::TEXT[], $2::TEXT[], $3::BIGINT[],
    $4::TIMESTAMPTZ[], $5::TIMESTAMPTZ[]
) AS input(folder_id, related_path, file_size, edited_time, created_time)
ON CONFLICT (folder_id, related_path) DO UPDATE SET
    file_size = EXCLUDED.file_size,
    edited_time = EXCLUDED.edited_time,
    created_time = EXCLUDED.created_time,
    update_time = CURRENT_TIMESTAMP
