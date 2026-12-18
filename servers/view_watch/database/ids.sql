
-- servers/view_watch/database/ids.sql
-- 完整备份后一次性迁移有序 ID 表, 保留观看视图依赖并创建只读关联视图.

BEGIN;
SET LOCAL lock_timeout = '10s';
SET LOCAL statement_timeout = '2min';
SET LOCAL search_path = public, pg_catalog;
LOCK TABLE public.ids IN ACCESS EXCLUSIVE MODE;

DO $migration$
DECLARE
    -- 保存替换表之前的观看视图定义, 避免依赖继续指向旧表.
    episode_view text;
BEGIN
    IF (SELECT array_agg(attname::text ORDER BY attnum)
        FROM pg_attribute
        WHERE attrelid = 'public.ids'::regclass AND attnum > 0 AND NOT attisdropped)
        IS DISTINCT FROM ARRAY['bgm_ani_id'] THEN
        RAISE EXCEPTION 'ids 必须是尚未迁移的单列 bgm_ani_id 表';
    END IF;
    IF EXISTS (SELECT 1 FROM public.ids WHERE bgm_ani_id IS NULL OR bgm_ani_id <= 0) THEN
        RAISE EXCEPTION 'ids 含有空值或非正整数, 迁移未执行';
    END IF;
    IF EXISTS (
        SELECT 1 FROM pg_class
        WHERE oid IN ('public.ids'::regclass, 'public.view_ids'::regclass)
          AND (relowner <> current_user::regrole OR relacl IS NOT NULL
            OR relrowsecurity OR reloptions IS NOT NULL)
    ) OR EXISTS (
        SELECT 1 FROM pg_trigger WHERE tgrelid = 'public.ids'::regclass AND NOT tgisinternal
    ) THEN
        RAISE EXCEPTION 'ids 或 view_ids 存在非预期所有者, 授权或自定义设置, 请先审阅';
    END IF;

    episode_view := pg_get_viewdef('public.view_watch_episode'::regclass, true);
    ALTER TABLE public.ids RENAME TO ids_before_index;
    CREATE TABLE public.ids (
        "index" integer GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
        bgm_ani_id integer NOT NULL,
        CONSTRAINT ids_bgm_ani_id_positive CHECK (bgm_ani_id > 0)
    );
    -- 旧表没有顺序字段, 首次迁移按动画 ID 排序, 后续导入按输入顺序编号.
    INSERT INTO public.ids (bgm_ani_id)
    SELECT bgm_ani_id FROM public.ids_before_index ORDER BY bgm_ani_id;
    CREATE INDEX ids_bgm_ani_id_idx ON public.ids (bgm_ani_id);

    EXECUTE 'CREATE OR REPLACE VIEW public.view_watch_episode AS ' || episode_view;
    -- PostgreSQL 不支持直接重排视图列, 必须重建; 禁止级联删除未知依赖.
    DROP VIEW public.view_ids;
    DROP TABLE public.ids_before_index;
END
$migration$;

COMMENT ON TABLE public.ids IS '按 index 保存导入顺序的 Bangumi 动画列表, 允许重复动画 ID';
COMMENT ON COLUMN public.ids."index" IS '当前列表主键, set-ids 覆盖时从 1 重新编号';
COMMENT ON COLUMN public.ids.bgm_ani_id IS '非空正整数 Bangumi 动画 ID, 不要求元数据已经入库';

CREATE VIEW public.view_ids AS
SELECT i."index",
    i.bgm_ani_id,
    ddp.ddp_ani_id,
    mikan.mikan_rss_id,
    ba.title AS bgm_ani_title,
    ba.title_cn AS bgm_ani_title_cn,
    ba.airdate AS bgm_ani_airdate,
    COALESCE(bgm_episodes.episode_count, 0::bigint) AS bgm_episode_count,
    da.title AS ddp_ani_title,
    COALESCE(ddp_episodes.episode_count, 0::bigint) AS ddp_episode_count,
    mr.title AS mikan_rss_title,
    ba.update_at AS bgm_ani_update_at,
    da.update_at AS ddp_ani_update_at,
    mr.update_datetime AS mikan_rss_update_at,
    COALESCE(ddp.anime_count, 0::bigint) AS ddp_anime_count,
    COALESCE(mikan.rss_count, 0::bigint) AS mikan_rss_count
FROM public.ids i
LEFT JOIN public.bangumi_anime ba ON ba.bgm_ani_id = i.bgm_ani_id
LEFT JOIN (
    SELECT bgm_ani_id, count(*) AS episode_count
    FROM public.bangumi_episode GROUP BY bgm_ani_id
) bgm_episodes ON bgm_episodes.bgm_ani_id = i.bgm_ani_id
LEFT JOIN (
    SELECT bgm_ani_id, min(ddp_ani_id) AS ddp_ani_id, count(*) AS anime_count
    FROM public.dandanplay_anime WHERE bgm_ani_id IS NOT NULL GROUP BY bgm_ani_id
) ddp ON ddp.bgm_ani_id = i.bgm_ani_id
LEFT JOIN public.dandanplay_anime da ON da.ddp_ani_id = ddp.ddp_ani_id
LEFT JOIN (
    SELECT anime.bgm_ani_id, count(*) AS episode_count
    FROM public.dandanplay_anime anime
    JOIN public.dandanplay_episode episode ON episode.ddp_ani_id = anime.ddp_ani_id
    WHERE anime.bgm_ani_id IS NOT NULL
    GROUP BY anime.bgm_ani_id
) ddp_episodes ON ddp_episodes.bgm_ani_id = i.bgm_ani_id
LEFT JOIN (
    SELECT bgm_ani_id, min(rss_id) AS mikan_rss_id, count(*) AS rss_count
    FROM public.mikan_rss WHERE bgm_ani_id IS NOT NULL GROUP BY bgm_ani_id
) mikan ON mikan.bgm_ani_id = i.bgm_ani_id
LEFT JOIN public.mikan_rss mr ON mr.rss_id = mikan.mikan_rss_id;

COMMENT ON VIEW public.view_ids IS '每个 index 一行, 关联展示最小 ID, 计数覆盖全部关联记录';
COMMENT ON COLUMN public.view_ids.bgm_episode_count IS '本地 Bangumi 剧集记录数, 不是 API 声明集数';
COMMENT ON COLUMN public.view_ids.ddp_episode_count IS '所有关联 Dandanplay 动画的本地剧集总数';
COMMENT ON COLUMN public.view_ids.ddp_anime_count IS '该 Bangumi ID 的全部 Dandanplay 动画关联数';
COMMENT ON COLUMN public.view_ids.mikan_rss_count IS '该 Bangumi ID 的全部 Mikan RSS 关联数';
NOTIFY pgrst, 'reload schema';
COMMIT;
