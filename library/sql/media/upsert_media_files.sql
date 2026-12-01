
-- library/sql/media/upsert_media_files.sql
-- 写入内容元数据并保留已有识别, 位置和流索引信息.
INSERT INTO public.media_file (file_sha256, pre16mib_md5, file_size)
SELECT DISTINCT ON (file_sha256) file_sha256, pre16mib_md5, file_size
FROM UNNEST($1::BYTEA[], $2::BYTEA[], $3::BIGINT[])
    AS input(file_sha256, pre16mib_md5, file_size)
ORDER BY file_sha256
ON CONFLICT (file_sha256) DO UPDATE SET
    pre16mib_md5 = EXCLUDED.pre16mib_md5,
    file_size = EXCLUDED.file_size
