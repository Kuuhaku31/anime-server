
-- library/sql/sqlite/drop_table.sql
-- 删除调用方已安全引用的 SQLite 目标表, 不存在时不报错.

DROP TABLE IF EXISTS {table};
