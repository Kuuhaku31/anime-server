
-- src/kg/sql/qb/upsert_logical_path_hashes.sql
-- 更新 qBittorrent 成功访问文件的逻辑路径 SHA-256.
INSERT INTO public.path_file (folder_id, related_path, file_sha256)
SELECT DISTINCT ON (folder_id, related_path)
    folder_id, related_path, file_sha256
FROM UNNEST($1::TEXT[], $2::TEXT[], $3::BYTEA[])
    AS input(folder_id, related_path, file_sha256)
ORDER BY folder_id, related_path
ON CONFLICT (folder_id, related_path) DO UPDATE SET
    file_sha256 = EXCLUDED.file_sha256
