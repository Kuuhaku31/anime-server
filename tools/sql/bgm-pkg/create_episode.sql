
-- tools/sql/bgm-pkg/create_episode.sql
-- 创建 SQLite Bangumi 剧集数据包表.

CREATE TABLE IF NOT EXISTS bangumi_episode (
    id INTEGER PRIMARY KEY,
    subject_id INTEGER,
    type INTEGER,
    name TEXT,
    name_cn TEXT,
    sort REAL,
    ep REAL,
    airdate TEXT,
    comment INTEGER,
    duration TEXT,
    duration_seconds INTEGER,
    desc TEXT,
    disc INTEGER
);
