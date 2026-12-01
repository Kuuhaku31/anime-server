
-- tools/sql/bgm-pkg/upsert_row.sql
-- 按动态列定义写入 SQLite Bangumi 数据, 主键冲突时更新其他字段.

INSERT INTO {table} ({names}) VALUES ({placeholders}) ON CONFLICT({primary_key}) DO UPDATE SET {updates};
