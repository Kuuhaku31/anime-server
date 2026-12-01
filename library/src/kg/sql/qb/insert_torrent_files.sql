
-- src/kg/sql/qb/insert_torrent_files.sql
-- 刷新种子文件大小并保留已有 SHA-256.
INSERT INTO public.torrent_file (torrent_hash_v1, relative_path, file_size)
SELECT $1, relative_path, file_size
FROM UNNEST($2::TEXT[], $3::BIGINT[]) AS input(relative_path, file_size)
ON CONFLICT (torrent_hash_v1, relative_path) DO UPDATE SET
    file_size = EXCLUDED.file_size
