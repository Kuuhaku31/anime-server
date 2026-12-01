
-- tools/sql/bgm-pkg/create_anime.sql
-- 创建 SQLite Bangumi 动画数据包表.

CREATE TABLE IF NOT EXISTS bangumi_anime (
    id INTEGER PRIMARY KEY,
    type INTEGER,
    name TEXT,
    name_cn TEXT,
    summary TEXT,
    series INTEGER,
    nsfw INTEGER,
    locked INTEGER,
    date TEXT,
    platform TEXT,
    volumes INTEGER,
    eps INTEGER,
    total_episodes INTEGER,
    rating_rank INTEGER,
    rating_total INTEGER,
    rating_score REAL,
    collection_wish INTEGER,
    collection_collect INTEGER,
    collection_doing INTEGER,
    collection_on_hold INTEGER,
    collection_dropped INTEGER,
    image_large TEXT,
    image_common TEXT,
    image_medium TEXT,
    image_small TEXT,
    image_grid TEXT,
    meta_tags TEXT,
    tags TEXT,
    official_site TEXT
);
