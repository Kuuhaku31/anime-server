
-- servers/media_watch/backend/sql/set_episode_id.sql
-- 更新授权媒体的剧集关联, 可检查原关联和调用方指定的路径以防并发修改.
-- $1 为 SHA-256, $2 为新剧集 ID, $3 控制原值检查, $4 为原剧集 ID.
-- $5 为授权 folder ID, $6 和 $7 为可选的指定 folder ID 与相对路径.

UPDATE public.media_file mf
SET ddp_epi_id = $2
WHERE mf.file_sha256 = $1
  AND (NOT $3::boolean OR mf.ddp_epi_id IS NOT DISTINCT FROM $4::bigint)
  AND EXISTS (
    SELECT 1
    FROM public.path_file pf
    JOIN public.path p ON p.folder_id = pf.folder_id AND p.related_path = pf.related_path
    WHERE pf.file_sha256 = mf.file_sha256 AND p.folder_id = $5
      AND ($6::text IS NULL OR (p.folder_id = $6 AND p.related_path = $7))
  );
