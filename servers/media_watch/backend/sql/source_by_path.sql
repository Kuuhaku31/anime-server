
-- servers/media_watch/backend/sql/source_by_path.sql
-- 读取指定授权路径的媒体身份和播放配置, $1 为 folder ID, $2 为相对路径.

SELECT encode(mf.file_sha256, 'hex') AS file_id, p.folder_id, p.related_path,
       p.file_size AS path_size, mf.file_size AS media_size,
       mf.watch_position, mf.video_stream_index, mf.audio_stream_index,
       mf.subtitle_stream_index
FROM public.path AS p
JOIN public.path_file AS pf
  ON pf.folder_id = p.folder_id AND pf.related_path = p.related_path
JOIN public.media_file AS mf ON mf.file_sha256 = pf.file_sha256
WHERE p.folder_id = $1 AND p.related_path = $2;
