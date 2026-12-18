
-- servers/view_watch/database/bangumi-anime-style.sql
-- 完整备份后扩展动画颜色和分类, 追加 IDs 视图字段并安装受限保存接口.

BEGIN;
SET LOCAL lock_timeout = '10s';
SET LOCAL statement_timeout = '2min';
LOCK TABLE public.bangumi_anime IN ACCESS EXCLUSIVE MODE;

-- 拒绝重复迁移或非预期结构, 不覆盖已有用户字段和自定义更新逻辑.
DO $migration$
BEGIN
    IF (SELECT array_agg(attname::text ORDER BY attnum) FROM pg_attribute
        WHERE attrelid = 'public.bangumi_anime'::regclass AND attnum > 0 AND NOT attisdropped)
        IS DISTINCT FROM ARRAY['bgm_ani_id', 'title', 'title_cn', 'airdate', 'summary',
            'ep_count', 'object_count', 'cover_url', 'official_site', 'update_at']
        OR (SELECT array_agg(attname::text ORDER BY attnum) FROM pg_attribute
            WHERE attrelid = 'public.view_ids'::regclass AND attnum > 0 AND NOT attisdropped)
        IS DISTINCT FROM ARRAY['index', 'bgm_ani_id', 'ddp_ani_id', 'mikan_rss_id',
            'bgm_ani_title', 'bgm_ani_title_cn', 'bgm_ani_airdate', 'bgm_episode_count',
            'ddp_ani_title', 'ddp_episode_count', 'mikan_rss_title', 'bgm_ani_update_at',
            'ddp_ani_update_at', 'mikan_rss_update_at', 'ddp_anime_count', 'mikan_rss_count'] THEN
        RAISE EXCEPTION '动画表或 IDs 视图结构与迁移前契约不一致, 请先审阅';
    END IF;
    IF EXISTS (
        SELECT 1 FROM pg_class
        WHERE oid IN ('public.bangumi_anime'::regclass, 'public.view_ids'::regclass)
          AND (relowner <> current_user::regrole OR relrowsecurity OR reloptions IS NOT NULL)
    ) OR EXISTS (
        SELECT 1 FROM pg_trigger
        WHERE tgrelid = 'public.bangumi_anime'::regclass AND NOT tgisinternal
    ) THEN
        RAISE EXCEPTION '动画表或 IDs 视图存在非预期所有者或自定义设置, 请先审阅';
    END IF;
END
$migration$;

ALTER TABLE public.bangumi_anime
    ADD COLUMN color integer,
    ADD COLUMN class text,
    ADD CONSTRAINT bangumi_anime_color_rgb24
        CHECK (color IS NULL OR color BETWEEN 0 AND 16777215);
COMMENT ON COLUMN public.bangumi_anime.color IS
    '用户维护的 24 位 RGB 背景色整数, NULL 使用默认背景, 不改变文字颜色';
COMMENT ON COLUMN public.bangumi_anime.class IS
    '用户维护的动画分类文本, NULL 表示未分类, 不由 Bangumi API 同步覆盖';

-- 只在末尾追加列, 保留原视图对象, 已有授权和前 16 列的类型及顺序.
CREATE OR REPLACE VIEW public.view_ids AS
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
    COALESCE(mikan.rss_count, 0::bigint) AS mikan_rss_count,
    ba.color,
    ba.class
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

COMMENT ON COLUMN public.view_ids.color IS '动画的可空 RGB 背景色, 相同 Bangumi ID 共享值';
COMMENT ON COLUMN public.view_ids.class IS '动画的可空分类文本, 相同 Bangumi ID 共享值';

-- 仅更新一条已有动画的用户字段, 校验旧值以防止覆盖其他页面的编辑.
CREATE FUNCTION public.save_bangumi_anime_style(
    target_bgm_ani_id integer,
    expected_color integer,
    expected_class text,
    new_color integer,
    new_class text
)
RETURNS jsonb
LANGUAGE plpgsql
VOLATILE
SECURITY DEFINER
SET search_path = pg_catalog, pg_temp
SET lock_timeout = '5s'
AS $function$
DECLARE
    -- 加锁读取的旧颜色和分类, 保留 NULL 语义用于并发校验.
    current_style record;
    -- 去除首尾空白后的分类, 空输入保存为 NULL.
    normalized_class text;
BEGIN
    IF target_bgm_ani_id IS NULL OR target_bgm_ani_id < 0
        OR new_color NOT BETWEEN 0 AND 16777215
        OR expected_color NOT BETWEEN 0 AND 16777215 THEN
        RAISE SQLSTATE 'PT400' USING MESSAGE = '动画 ID 或 RGB 颜色整数无效';
    END IF;

    SELECT anime.color, anime.class INTO current_style
    FROM public.bangumi_anime anime
    WHERE anime.bgm_ani_id = target_bgm_ani_id
    FOR UPDATE;
    IF NOT FOUND THEN
        RAISE SQLSTATE 'PT404' USING MESSAGE = '动画元数据不存在, 请先同步 Bangumi 信息';
    END IF;
    IF current_style.color IS DISTINCT FROM expected_color
        OR current_style.class IS DISTINCT FROM expected_class THEN
        RAISE SQLSTATE 'PT409' USING MESSAGE = '动画颜色或分类已被其他操作修改, 请刷新核对后重试';
    END IF;

    normalized_class := NULLIF(regexp_replace(new_class, '^[[:space:]]+|[[:space:]]+$', '', 'g'), '');
    UPDATE public.bangumi_anime
    SET color = new_color, class = normalized_class
    WHERE bgm_ani_id = target_bgm_ani_id;
    RETURN jsonb_build_object('bgm_ani_id', target_bgm_ani_id, 'color', new_color, 'class', normalized_class);
END
$function$;

REVOKE ALL ON FUNCTION public.save_bangumi_anime_style(integer, integer, text, integer, text) FROM PUBLIC;
COMMENT ON FUNCTION public.save_bangumi_anime_style(integer, integer, text, integer, text) IS
    '校验颜色范围和完整旧值后保存动画颜色与分类, 不修改同步时间或其他元数据';
NOTIFY pgrst, 'reload schema';
COMMIT;
