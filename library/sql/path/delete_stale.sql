
-- library/sql/path/delete_stale.sql
-- 删除完整扫描中已不存在的路径并级联删除路径哈希.
DELETE FROM public.path
WHERE folder_id = $1
  AND NOT (related_path = ANY($2::TEXT[]))
