
-- src/kg/sql/qb/delete_stale_torrent_files.sql
-- 删除完整 qBittorrent 快照中已不存在的种子文件.
DELETE FROM public.torrent_file
WHERE torrent_hash_v1 = $1
  AND NOT (relative_path = ANY($2::TEXT[]))
