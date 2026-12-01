
-- tools/sql/scan-files/recreate_files.sql
-- 重建 SQLite 扫描文件表.

DROP TABLE IF EXISTS file;
CREATE TABLE file (
    folder TEXT NOT NULL,
    name TEXT NOT NULL
);
