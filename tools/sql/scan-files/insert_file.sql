
-- tools/sql/scan-files/insert_file.sql
-- 写入扫描得到的文件目录和文件名.

INSERT INTO file (folder, name) VALUES (?1, ?2);
