
-- tools/sql/ods2pg/lock_table.sql
-- 在校验目标列之前以 ROW EXCLUSIVE 模式锁定 PostgreSQL 目标表.

LOCK TABLE {qualified_table} IN ROW EXCLUSIVE MODE;
