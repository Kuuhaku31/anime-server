
-- servers/media_watch/backend/sql/save_configs_by_path.sql
-- 原子替换授权路径对应媒体的观看位置和流选择, 不修改内容身份和剧集关联.
-- $1 为 folder ID, $2 为相对路径, $3 为观看位置, $4 到 $6 为视频, 音频和字幕流索引.

UPDATE public.media_file AS mf
SET watch_position = $3,
    video_stream_index = $4,
    audio_stream_index = $5,
    subtitle_stream_index = $6
FROM public.path AS p
JOIN public.path_file AS pf
  ON pf.folder_id = p.folder_id AND pf.related_path = p.related_path
WHERE p.folder_id = $1 AND p.related_path = $2
  AND mf.file_sha256 = pf.file_sha256
RETURNING encode(mf.file_sha256, 'hex');
