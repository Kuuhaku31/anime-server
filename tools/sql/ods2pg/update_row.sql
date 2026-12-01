
-- tools/sql/ods2pg/update_row.sql
-- 按映射主键更新 PostgreSQL 记录, 只修改指定字段.

UPDATE {schema}.{table} SET {updates} WHERE {conditions};
