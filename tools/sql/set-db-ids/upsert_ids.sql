
-- tools/sql/set-db-ids/upsert_ids.sql
-- 写入 SQLite ID 对照记录, 主键冲突时覆盖旧记录.

INSERT OR REPLACE INTO ids (bgm_id, mikan_id, ddp_id) VALUES (?1, ?2, ?3);
