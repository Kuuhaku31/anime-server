
-- library/sql/sqlite/insert_row.sql
-- 使用已安全引用的表列名称和参数占位符写入一行, 实际值由调用方绑定.

INSERT INTO {table} ({columns}) VALUES ({placeholders});
