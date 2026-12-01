
-- tools/sql/set-db-ids/recreate_ids.sql
-- 重建 SQLite ID 对照表.

DROP TABLE IF EXISTS ids;
CREATE TABLE ids (
    bgm_id INTEGER PRIMARY KEY,
    mikan_id INTEGER,
    ddp_id INTEGER
);
