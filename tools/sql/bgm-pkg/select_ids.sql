
-- tools/sql/bgm-pkg/select_ids.sql
-- 按 ID 排序读取 SQLite Bangumi 待处理 ID.

SELECT id FROM bangumi_anime_ids ORDER BY id;
