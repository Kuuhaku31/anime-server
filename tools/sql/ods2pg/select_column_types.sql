
-- tools/sql/ods2pg/select_column_types.sql
-- 读取 PostgreSQL 目标表的列类型及生成列和标识列属性.

SELECT a.attname, pg_catalog.format_type(a.atttypid, a.atttypmod),
       (a.attgenerated <> '') AS generated, a.attidentity = 'a' AS identity_always
FROM pg_catalog.pg_class c
JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
JOIN pg_catalog.pg_attribute a ON a.attrelid = c.oid
WHERE n.nspname = $1 AND c.relname = $2 AND c.relkind IN ('r', 'p')
  AND a.attnum > 0 AND NOT a.attisdropped;
