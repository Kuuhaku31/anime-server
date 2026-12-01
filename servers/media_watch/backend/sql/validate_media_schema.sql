
-- servers/media_watch/backend/sql/validate_media_schema.sql
-- 只读验证媒体索引和播放配置所需字段, 不读取记录或修改共享表结构.

SELECT p.folder_id, p.related_path, p.file_size, pf.file_sha256,
       mf.file_size, mf.ddp_epi_id, mf.watch_position, mf.video_stream_index,
       mf.audio_stream_index, mf.subtitle_stream_index
FROM public.path AS p
JOIN public.path_file AS pf
  ON pf.folder_id = p.folder_id AND pf.related_path = p.related_path
JOIN public.media_file AS mf ON mf.file_sha256 = pf.file_sha256
LIMIT 0;
