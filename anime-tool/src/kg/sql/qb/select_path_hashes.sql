
-- src/kg/sql/qb/select_path_hashes.sql
-- 按输入顺序读取 Torrent File 与 Path File 哈希.
SELECT tf.file_sha256, pf.file_sha256
FROM UNNEST(
    $1::BYTEA[], $2::TEXT[], $3::TEXT[], $4::TEXT[]
) WITH ORDINALITY AS input(torrent_hash_v1, relative_path, folder_id, related_path, ord)
LEFT JOIN public.torrent_file AS tf
    ON tf.torrent_hash_v1 = input.torrent_hash_v1
    AND tf.relative_path = input.relative_path
LEFT JOIN public.path_file AS pf
    ON pf.folder_id = input.folder_id
    AND pf.related_path = input.related_path
ORDER BY input.ord
