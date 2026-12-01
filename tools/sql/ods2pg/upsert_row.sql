
-- tools/sql/ods2pg/upsert_row.sql
-- 按动态字段映射写入 PostgreSQL 记录, 主键冲突时更新指定字段.

INSERT INTO {schema}.{table} ({columns}) VALUES ({values}) ON CONFLICT ({conflict}) DO UPDATE SET {updates};
