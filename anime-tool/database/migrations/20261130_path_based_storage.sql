
-- database/migrations/20261130_path_based_storage.sql
-- 将数据库绝对路径和独立文件元数据迁移为逻辑路径结构.
BEGIN;

LOCK TABLE public.path_file, public.file, public.media_file,
    public.torrent, public.torrent_file, public.in_qb,
    public.torrent_in_qb, public.mikan_rss, public.mikan_torrent, public.ids,
    public.watch_episode IN ACCESS EXCLUSIVE MODE;

DO $$
BEGIN
    IF (SELECT count(*) FROM public.path_file) <> 13444 THEN
        RAISE EXCEPTION 'path_file 基线不符, 迁移已停止';
    END IF;
    IF (SELECT count(*) FROM public.file) <> 12378
       OR EXISTS (SELECT 1 FROM public.file WHERE pre16mib_md5 IS NULL) THEN
        RAISE EXCEPTION 'file 行数或 MD5 基线不符, 迁移已停止';
    END IF;
    IF (SELECT count(*) FROM public.media_file) <> 620
       OR EXISTS (
           SELECT 1 FROM public.media_file AS m
           LEFT JOIN public.file AS f ON f.sha256 = m.sha256
           WHERE f.sha256 IS NULL
       ) THEN
        RAISE EXCEPTION 'media_file 基线不符, 迁移已停止';
    END IF;
    IF EXISTS (
        SELECT 1
        FROM public.path_file AS p
        LEFT JOIN public.file AS f ON f.sha256 = p.file_sha256
        WHERE f.sha256 IS NULL
    ) THEN
        RAISE EXCEPTION '存在没有 file 元数据的路径哈希, 迁移已停止';
    END IF;
    IF EXISTS (
        SELECT 1 FROM public.path_file
        WHERE left(lower(absolute_path), length('D:\qb\downloads\'))
              <> lower('D:\qb\downloads\')
    ) THEN
        RAISE EXCEPTION '存在不属于已审计根目录的路径, 迁移已停止';
    END IF;
    IF EXISTS (
        SELECT 1
        FROM public.path_file
        GROUP BY replace(
            substring(absolute_path FROM length('D:\qb\downloads\') + 1),
            E'\\', '/'
        )
        HAVING count(DISTINCT file_sha256) > 1
    ) THEN
        RAISE EXCEPTION '逻辑路径别名存在 SHA-256 冲突, 迁移已停止';
    END IF;
    IF (SELECT count(*) FROM public.torrent) <> 1823
       OR (SELECT count(*) FROM public.torrent_file) <> 14598
       OR (SELECT count(*) FROM public.in_qb) <> 796
       OR (SELECT count(*) FROM public.torrent_in_qb) <> 0 THEN
        RAISE EXCEPTION 'Torrent 数据基线不符, 迁移已停止';
    END IF;
END
$$;

DROP VIEW public.view_watch;
DROP VIEW public.view_watch_episode;
DROP VIEW public.view_mikan_torrent;
DROP VIEW public.view_media_file;
DROP VIEW public.view_path_file;
DROP VIEW public.view_torrent_file;
DROP VIEW public.view_torrent;
DROP VIEW public.view_ids;
DROP VIEW public.view_dandanplay_danmaku;
DROP VIEW public.view_bangumi_episode;
DROP VIEW public.view_bangumi_anime;

CREATE TABLE public.path_new (
    folder_id text NOT NULL,
    related_path text NOT NULL,
    file_size bigint NOT NULL,
    edited_time timestamp with time zone,
    created_time timestamp with time zone,
    update_time timestamp with time zone NOT NULL DEFAULT CURRENT_TIMESTAMP,
    CONSTRAINT path_new_pkey PRIMARY KEY (folder_id, related_path),
    CONSTRAINT path_folder_id_format CHECK (folder_id ~ '^[A-Za-z0-9_-]{1,64}$'),
    CONSTRAINT path_related_path_format CHECK (
        related_path ~ '^[^/]+(/[^/]+)*$'
        AND related_path !~ E'\\\\'
        AND related_path !~ '(^|/)\.{1,2}(/|$)'
    ),
    CONSTRAINT path_file_size_nonnegative CHECK (file_size >= 0)
);

CREATE INDEX path_new_folder_update_idx
    ON public.path_new USING btree (folder_id, update_time);

CREATE TABLE public.path_file_new (
    folder_id text NOT NULL,
    related_path text NOT NULL,
    file_sha256 bytea NOT NULL,
    CONSTRAINT path_file_new_pkey PRIMARY KEY (folder_id, related_path),
    CONSTRAINT path_file_new_hash_length CHECK (octet_length(file_sha256) = 32),
    CONSTRAINT path_file_new_path_fk FOREIGN KEY (folder_id, related_path)
        REFERENCES public.path_new(folder_id, related_path) ON DELETE CASCADE
);

CREATE INDEX path_file_new_hash_idx
    ON public.path_file_new USING btree (file_sha256, folder_id, related_path);

CREATE TABLE public.media_file_new (
    file_sha256 bytea NOT NULL,
    pre16mib_md5 bytea NOT NULL,
    file_size bigint NOT NULL,
    ddp_epi_id bigint,
    "offset" double precision,
    watch_position double precision,
    video_stream_index integer,
    audio_stream_index integer,
    subtitle_stream_index integer,
    CONSTRAINT media_file_new_pkey PRIMARY KEY (file_sha256),
    CONSTRAINT media_file_new_sha256_length CHECK (octet_length(file_sha256) = 32),
    CONSTRAINT media_file_new_md5_length CHECK (octet_length(pre16mib_md5) = 16),
    CONSTRAINT media_file_new_size_positive CHECK (file_size > 0),
    CONSTRAINT media_file_new_ddp_epi_id_range CHECK (ddp_epi_id IS NULL OR ddp_epi_id >= -1),
    CONSTRAINT media_file_new_offset_finite CHECK (
        "offset" IS NULL OR ("offset" > '-Infinity'::double precision
        AND "offset" < 'Infinity'::double precision)
    ),
    CONSTRAINT media_file_new_watch_position_range CHECK (
        watch_position IS NULL OR (watch_position >= 0
        AND watch_position < 'Infinity'::double precision)
    ),
    CONSTRAINT media_file_new_video_stream_index CHECK (video_stream_index IS NULL OR video_stream_index >= 0),
    CONSTRAINT media_file_new_audio_stream_index CHECK (audio_stream_index IS NULL OR audio_stream_index >= 0),
    CONSTRAINT media_file_new_subtitle_stream_index CHECK (subtitle_stream_index IS NULL OR subtitle_stream_index >= 0)
);

CREATE INDEX media_file_new_ddp_epi_id_idx
    ON public.media_file_new USING btree (ddp_epi_id);

WITH source_rows AS (
    SELECT
        'qb'::text AS folder_id,
        replace(
            substring(p.absolute_path FROM length('D:\qb\downloads\') + 1),
            E'\\', '/'
        ) AS related_path,
        p.file_sha256,
        p.created_time,
        p.update_time,
        f.byte_count AS file_size
    FROM public.path_file AS p
    JOIN public.file AS f ON f.sha256 = p.file_sha256
),
folded AS (
    SELECT
        folder_id,
        related_path,
        min(file_size) AS file_size,
        min(created_time) AS created_time,
        max(update_time) AS update_time,
        decode(min(encode(file_sha256, 'hex')), 'hex') AS file_sha256
    FROM source_rows
    GROUP BY folder_id, related_path
)
INSERT INTO public.path_new (
    folder_id, related_path, file_size, created_time, update_time
)
SELECT folder_id, related_path, file_size, created_time, update_time
FROM folded;

WITH source_rows AS (
    SELECT
        'qb'::text AS folder_id,
        replace(
            substring(p.absolute_path FROM length('D:\qb\downloads\') + 1),
            E'\\', '/'
        ) AS related_path,
        p.file_sha256
    FROM public.path_file AS p
),
folded AS (
    SELECT folder_id, related_path,
        decode(min(encode(file_sha256, 'hex')), 'hex') AS file_sha256
    FROM source_rows
    GROUP BY folder_id, related_path
)
INSERT INTO public.path_file_new (folder_id, related_path, file_sha256)
SELECT folder_id, related_path, file_sha256
FROM folded;

INSERT INTO public.media_file_new (
    file_sha256, pre16mib_md5, file_size, ddp_epi_id, "offset",
    watch_position, video_stream_index, audio_stream_index, subtitle_stream_index
)
SELECT
    m.sha256,
    f.pre16mib_md5,
    f.byte_count,
    m.ddp_epi_id,
    NULL,
    m.postiton::double precision,
    m.video_stream_index::integer,
    m.audio_stream_index::integer,
    m.subtitle_stream_index::integer
FROM public.media_file AS m
JOIN public.file AS f ON f.sha256 = m.sha256;

DO $$
BEGIN
    IF (SELECT count(*) FROM public.path_new) <> 13374
       OR (SELECT count(*) FROM public.path_file_new) <> 13374 THEN
        RAISE EXCEPTION '迁移路径行数不是预期的 13374, 迁移已停止';
    END IF;
    IF (SELECT count(DISTINCT file_sha256) FROM public.path_file_new) <> 12378 THEN
        RAISE EXCEPTION '迁移后唯一 SHA-256 数不是预期的 12378, 迁移已停止';
    END IF;
    IF (SELECT count(*) FROM public.media_file_new) <> 620 THEN
        RAISE EXCEPTION '迁移后 media_file 行数不是预期的 620, 迁移已停止';
    END IF;
END
$$;

ALTER TABLE public.path_file RENAME TO path_file_legacy;
ALTER TABLE public.path_file_new RENAME TO path_file;
ALTER TABLE public.path_new RENAME TO path;
ALTER TABLE public.media_file RENAME TO media_file_legacy;
ALTER TABLE public.media_file_new RENAME TO media_file;

DROP TABLE public.path_file_legacy;
DROP TABLE public.media_file_legacy;

ALTER TABLE public.torrent_file DROP CONSTRAINT fk_torrent_file_sha256;
DROP INDEX IF EXISTS public.fki_fk_torrent_file_sha256;
ALTER TABLE public.torrent_file RENAME COLUMN sha256 TO file_sha256;
ALTER TABLE public.torrent_file ADD COLUMN file_size bigint;
ALTER TABLE public.torrent_file
    ADD CONSTRAINT torrent_file_size_nonnegative CHECK (file_size IS NULL OR file_size >= 0);
ALTER TABLE public.torrent_file
    ADD CONSTRAINT torrent_file_sha256_length CHECK (
        file_sha256 IS NULL OR octet_length(file_sha256) = 32
    );
CREATE INDEX torrent_file_file_sha256_idx
    ON public.torrent_file USING btree (file_sha256);

ALTER TABLE public.torrent RENAME COLUMN hash_v1 TO torrent_hash_v1;
ALTER TABLE public.torrent DROP CONSTRAINT hash_v1_length;
ALTER TABLE public.torrent
    ADD CONSTRAINT torrent_hash_v1_length CHECK (octet_length(torrent_hash_v1) = 20);
ALTER TABLE public.torrent
    ADD CONSTRAINT torrent_contents_nonempty CHECK (octet_length(contents) > 0);
ALTER TABLE public.torrent_file DROP CONSTRAINT relative_path_format;
ALTER TABLE public.torrent_file
    ADD CONSTRAINT torrent_file_relative_path_format CHECK (
        relative_path ~ '^[^/]+(/[^/]+)*$'
        AND relative_path !~ E'\\\\'
        AND relative_path !~ '(^|/)\.{1,2}(/|$)'
    );

DROP TABLE public.file;
DROP TABLE public.torrent_in_qb;

ALTER TABLE public.mikan_torrent
    ADD CONSTRAINT mikan_torrent_file_size_nonnegative CHECK (
        file_byte_count IS NULL OR file_byte_count >= 0
    );
ALTER TABLE public.mikan_rss
    ALTER COLUMN update_datetime SET DEFAULT CURRENT_TIMESTAMP,
    ALTER COLUMN update_datetime SET NOT NULL;

ALTER TABLE public.dandanplay_danmaku
    DROP CONSTRAINT fk_dandanplay_danmaku_ddp_epi_id;
ALTER TABLE public.dandanplay_danmaku
    ADD CONSTRAINT fk_dandanplay_danmaku_ddp_epi_id
    FOREIGN KEY (ddp_epi_id) REFERENCES public.dandanplay_episode(ddp_epi_id)
    ON DELETE CASCADE;

CREATE OR REPLACE FUNCTION public.url_encode_path(input_path text)
RETURNS text
LANGUAGE plpgsql
IMMUTABLE
STRICT
PARALLEL SAFE
AS $$
DECLARE
    bytes bytea := convert_to(input_path, 'UTF8');
    result text := '';
    current_byte integer;
    index integer;
BEGIN
    FOR index IN 0..octet_length(bytes) - 1 LOOP
        current_byte := get_byte(bytes, index);
        IF (current_byte BETWEEN 48 AND 57)
           OR (current_byte BETWEEN 65 AND 90)
           OR (current_byte BETWEEN 97 AND 122)
           OR current_byte IN (45, 46, 47, 95, 126) THEN
            result := result || chr(current_byte);
        ELSE
            result := result || '%' || upper(lpad(to_hex(current_byte), 2, '0'));
        END IF;
    END LOOP;
    RETURN result;
END
$$;

COMMENT ON FUNCTION public.url_encode_path(text)
    IS '按 UTF-8 字节编码逻辑路径, 保留路径分隔符和 URL 非保留字符';

CREATE VIEW public.view_bangumi_anime AS
SELECT bgm_ani_id, title, title_cn, airdate, summary, ep_count, object_count,
    cover_url, official_site,
    update_at AT TIME ZONE current_setting('timezone') AS update_at
FROM public.bangumi_anime
ORDER BY bgm_ani_id;

CREATE VIEW public.view_bangumi_episode AS
SELECT bgm_epi_id, bgm_ani_id, title, title_cn, airdate, summary, sort, ep,
    duration, update_at AT TIME ZONE current_setting('timezone') AS update_at
FROM public.bangumi_episode
ORDER BY bgm_ani_id, bgm_epi_id;

CREATE VIEW public.view_dandanplay_danmaku AS
SELECT ddd.cid, ddd.ddp_epi_id, dde.title,
    ddd.appear_time AS appear_time_sec,
    make_interval(secs => ddd.appear_time)::text AS appear_time_str,
    ddd.user_id, ddd.color, ddd.content AS contents, ddd.raw_p,
    ddd.update_at AS danmaku_update_at
FROM public.dandanplay_danmaku AS ddd
LEFT JOIN public.dandanplay_episode AS dde ON ddd.ddp_epi_id = dde.ddp_epi_id
ORDER BY ddd.ddp_epi_id, ddd.appear_time;

CREATE VIEW public.view_ids AS
SELECT ids.bgm_ani_id, da.ddp_ani_id, mr.rss_id AS mikan_rss_id,
    ba.title AS bgm_ani_title, mr.title AS mikan_rss_title,
    da.title AS ddp_ani_title
FROM public.ids
LEFT JOIN public.bangumi_anime AS ba ON ids.bgm_ani_id = ba.bgm_ani_id
LEFT JOIN public.mikan_rss AS mr ON ids.bgm_ani_id = mr.bgm_ani_id
LEFT JOIN public.dandanplay_anime AS da ON ids.bgm_ani_id = da.bgm_ani_id;

CREATE VIEW public.view_path_file AS
SELECT p.folder_id AS file_folder_id,
    p.related_path AS file_related_path,
    NULLIF(regexp_replace(p.related_path, '/[^/]+$', ''), p.related_path) AS file_directory,
    regexp_replace(p.related_path, '^.*/', '') AS file_filename,
    substring(p.related_path, '\.([^.]*)$') AS file_extension,
    pf.file_sha256 AS file_sha256_data,
    encode(pf.file_sha256, 'hex') AS file_sha256_str,
    p.created_time AT TIME ZONE current_setting('TimeZone') AS file_created_time,
    p.update_time AT TIME ZONE current_setting('TimeZone') AS file_update_time,
    'https://files.kuuhaku.dedyn.io/d/yani-d/qb/downloads/'
        || public.url_encode_path(p.related_path) AS file_openlist_url
FROM public.path AS p
LEFT JOIN public.path_file AS pf
    ON pf.folder_id = p.folder_id AND pf.related_path = p.related_path;

CREATE VIEW public.view_media_file AS
SELECT encode(m.file_sha256, 'hex') AS file_sha256,
    encode(m.pre16mib_md5, 'hex') AS pre16mib_md5,
    m.file_size AS size_int,
    public.format_bytes(m.file_size) AS size_str,
    p.folder_id AS file_folder_id,
    p.related_path AS file_related_path,
    regexp_replace(p.related_path, '^.*/', '') AS real_file_filename,
    substring(p.related_path, '\.([^.]*)$') AS real_file_extension,
    p.created_time AS real_file_create_at,
    p.update_time AS real_file_update_at,
    m.ddp_epi_id,
    dde.ddp_ani_id,
    dda.title AS ddp_ani_title,
    dde.ep AS ddp_epi_ep,
    dde.title AS ddp_epi_title,
    dde.airdate AS ddp_epi_airdate,
    m.watch_position,
    m.video_stream_index AS watch_video_stream_index,
    m.audio_stream_index AS watch_audio_stream_index,
    m.subtitle_stream_index,
    encode(tf.torrent_hash_v1, 'hex') AS torrent_hash_v1,
    t.category AS torrent_category,
    t.title AS torrent_title,
    tf.relative_path AS torrent_relative_path,
    COALESCE(tf.torrent_file_count, 0::bigint) AS torrent_file_count,
    mr.rss_id AS mikan_rss_id,
    mr.title AS mikan_rss_title,
    mt.title AS mikan_torrent_title,
    mt.description AS mikan_torrent_description,
    mt.pub_datetime AS mikan_torrent_pub_at,
    mr.update_datetime AS mikan_rss_update_at,
    mt.update_time AS mikan_torrent_update_at
FROM public.media_file AS m
LEFT JOIN public.path_file AS pf ON pf.file_sha256 = m.file_sha256
LEFT JOIN public.path AS p
    ON p.folder_id = pf.folder_id AND p.related_path = pf.related_path
LEFT JOIN LATERAL (
    SELECT tf1.torrent_hash_v1, tf1.relative_path,
        count(*) OVER () AS torrent_file_count
    FROM public.torrent_file AS tf1
    WHERE tf1.file_sha256 = m.file_sha256
    ORDER BY tf1.torrent_hash_v1, tf1.relative_path
    LIMIT 1
) AS tf ON true
LEFT JOIN public.torrent AS t ON t.torrent_hash_v1 = tf.torrent_hash_v1
LEFT JOIN public.mikan_torrent AS mt ON t.torrent_hash_v1 = mt.hash_v1
LEFT JOIN public.mikan_rss AS mr ON mt.mikan_rss_id = mr.rss_id
LEFT JOIN public.dandanplay_episode AS dde ON m.ddp_epi_id = dde.ddp_epi_id
LEFT JOIN public.dandanplay_anime AS dda ON dde.ddp_ani_id = dda.ddp_ani_id;

CREATE VIEW public.view_mikan_torrent AS
SELECT encode(mt.hash_v1, 'hex') AS mikan_torrent_hash_v1,
    mt.mikan_rss_id,
    mr.title AS mikan_rss_title,
    mt.file_byte_count AS mikan_torrent_file_size,
    public.format_bytes(mt.file_byte_count) AS file_size,
    mt.title AS mikan_torrent_title,
    mt.description AS mikan_torrent_description,
    'https://mikanani.me/Download/'
        || to_char(mt.pub_datetime AT TIME ZONE 'Asia/Shanghai', 'YYYYMMDD')
        || '/' || encode(mt.hash_v1, 'hex') || '.torrent' AS mikan_torrent_download_url,
    'https://mikanani.me/Home/Episode/' || encode(mt.hash_v1, 'hex')
        AS mikan_torrent_page_url,
    mt.pub_datetime AT TIME ZONE current_setting('TimeZone') AS mikan_torrent_pub_at,
    mt.update_time AT TIME ZONE current_setting('TimeZone') AS mikan_torrent_update_at,
    CASE WHEN EXISTS (
        SELECT 1 FROM public.in_qb WHERE mt.hash_v1 = in_qb.torrent_hash_v1
    ) THEN 1 ELSE 0 END AS in_qb,
    encode(tf.file_sha256, 'hex') AS mikan_torrent_file_sha256,
    vpf.file_folder_id AS mikan_torrent_file_folder_id,
    vpf.file_related_path AS mikan_torrent_file_related_path,
    vpf.file_filename AS mikan_torrent_file_filename,
    vpf.file_extension AS mikan_torrent_file_extension,
    vpf.file_openlist_url AS mikan_torrent_file_url,
    mf.ddp_epi_id
FROM public.mikan_torrent AS mt
LEFT JOIN public.mikan_rss AS mr ON mt.mikan_rss_id = mr.rss_id
LEFT JOIN public.torrent_file AS tf ON tf.torrent_hash_v1 = mt.hash_v1
LEFT JOIN public.view_path_file AS vpf ON tf.file_sha256 = vpf.file_sha256_data
LEFT JOIN public.media_file AS mf ON tf.file_sha256 = mf.file_sha256
ORDER BY mt.mikan_rss_id, mt.title;

CREATE VIEW public.view_torrent AS
SELECT encode(torrent_hash_v1, 'hex') AS hash_v1, title, category
FROM public.torrent
ORDER BY category, title;

CREATE VIEW public.view_torrent_file AS
SELECT encode(torrent_hash_v1, 'hex') AS torrent_hash_v1,
    NULLIF(regexp_replace(relative_path, '/[^/]+$', ''), relative_path) AS relative_directory,
    regexp_replace(relative_path, '^.*/', '') AS filename,
    encode(torrent_hash_v1, 'hex') AS sha256
FROM public.torrent_file;

CREATE VIEW public.view_watch AS
SELECT encode(mt.hash_v1, 'hex') AS mikan_torrent_hash_v1,
    encode(tf.file_sha256, 'hex') AS file_sha256,
    mt.mikan_rss_id,
    mr.title AS mikan_rss_title,
    mt.file_byte_count AS mikan_torrent_file_size,
    public.format_bytes(mt.file_byte_count) AS file_size,
    mt.title AS mikan_torrent_title,
    mt.description AS mikan_torrent_description,
    'https://mikanani.me/Download/'
        || to_char(mt.pub_datetime AT TIME ZONE 'Asia/Shanghai', 'YYYYMMDD')
        || '/' || encode(mt.hash_v1, 'hex') || '.torrent' AS mikan_torrent_download_url,
    'https://mikanani.me/Home/Episode/' || encode(mt.hash_v1, 'hex')
        AS mikan_torrent_page_url,
    to_char(mt.pub_datetime AT TIME ZONE current_setting('TimeZone'), 'MM/DD HH')
        AS mikan_torrent_pub_at,
    to_char(mt.update_time AT TIME ZONE current_setting('TimeZone'), 'MM/DD HH')
        AS mikan_torrent_update_at,
    CASE WHEN EXISTS (
        SELECT 1 FROM public.in_qb WHERE mt.hash_v1 = in_qb.torrent_hash_v1
    ) THEN 1 ELSE 0 END AS in_qb,
    vpf.file_folder_id,
    vpf.file_related_path,
    vpf.file_directory,
    vpf.file_filename,
    vpf.file_extension,
    vpf.file_openlist_url AS file_url,
    mf.ddp_epi_id,
    da.ddp_ani_id,
    ba.bgm_ani_id,
    da.title AS dandanplay_anime_title,
    de.ep AS dandanplay_episode_ep,
    de.title AS dandanplay_episode_title,
    (
        SELECT max(dan.update_at)
        FROM public.dandanplay_danmaku AS dan
        WHERE dan.ddp_epi_id = de.ddp_epi_id
    ) AT TIME ZONE current_setting('TimeZone') AS dandanplay_episode_danmaku_update_at,
    ba.title AS bangumi_anime_title
FROM public.view_path_file AS vpf
JOIN public.media_file AS mf ON vpf.file_sha256_data = mf.file_sha256
LEFT JOIN public.torrent_file AS tf ON tf.file_sha256 = mf.file_sha256
FULL JOIN public.mikan_torrent AS mt ON mt.hash_v1 = tf.torrent_hash_v1
LEFT JOIN public.torrent AS t ON t.torrent_hash_v1 = mt.hash_v1
LEFT JOIN public.mikan_rss AS mr ON mt.mikan_rss_id = mr.rss_id
LEFT JOIN public.dandanplay_episode AS de ON mf.ddp_epi_id = de.ddp_epi_id
LEFT JOIN public.dandanplay_anime AS da ON de.ddp_ani_id = da.ddp_ani_id
LEFT JOIN public.bangumi_anime AS ba ON da.bgm_ani_id = ba.bgm_ani_id
ORDER BY mt.mikan_rss_id, mt.title, vpf.file_filename;

CREATE VIEW public.view_watch_episode AS
SELECT be.bgm_epi_id, be.bgm_ani_id, da.ddp_ani_id,
    mr.rss_id AS mikan_rss_id,
    ba.title AS bgm_ani_title,
    be.ep AS bgm_epi_ep,
    be.title AS bgm_epi_title,
    we.watched_at,
    we.rating,
    be.airdate AS bgm_epi_airdate,
    extract(isodow FROM be.airdate)::integer AS bgm_epi_weekday,
    mr.title AS mikan_rss_title
FROM public.bangumi_episode AS be
JOIN public.bangumi_anime AS ba ON ba.bgm_ani_id = be.bgm_ani_id
LEFT JOIN public.watch_episode AS we ON be.bgm_epi_id = we.bgm_epi_id
LEFT JOIN public.dandanplay_anime AS da ON be.bgm_ani_id = da.bgm_ani_id
LEFT JOIN public.mikan_rss AS mr ON be.bgm_ani_id = mr.bgm_ani_id
WHERE be.bgm_ani_id IN (SELECT ids.bgm_ani_id FROM public.ids);

GRANT SELECT (file_sha256, ddp_epi_id), UPDATE (ddp_epi_id)
    ON public.media_file TO watch_user;
GRANT SELECT ON public.view_watch, public.view_watch_episode TO watch_user;
GRANT DELETE ON public.watch_episode TO watch_user;
GRANT SELECT (bgm_epi_id), INSERT (bgm_epi_id), UPDATE (bgm_epi_id)
    ON public.watch_episode TO watch_user;
GRANT SELECT (watched_at), INSERT (watched_at), UPDATE (watched_at)
    ON public.watch_episode TO watch_user;
GRANT SELECT (rating), INSERT (rating), UPDATE (rating)
    ON public.watch_episode TO watch_user;

NOTIFY pgrst, 'reload schema';

COMMIT;
