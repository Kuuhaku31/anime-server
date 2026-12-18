
-- servers/view_watch/database/ids-order.sql
-- 校验完整快照后原子重建动画 ID 默认顺序, 保留重复记录并拒绝并发覆盖.

BEGIN;
SET LOCAL lock_timeout = '10s';
SET LOCAL statement_timeout = '2min';

-- 只允许完整索引排列, 不接受新的动画 ID 或部分列表覆盖.
CREATE OR REPLACE FUNCTION public.save_ids_order(expected_ids jsonb, ordered_indexes integer[])
RETURNS integer
LANGUAGE plpgsql
VOLATILE
SECURITY DEFINER
SET search_path = pg_catalog, pg_temp
SET lock_timeout = '5s'
AS $function$
DECLARE
    -- 按旧 index 排序的数据库快照, 用于检测并发导入或重排.
    current_ids jsonb;
    -- 当前全部主键, 用于验证提交的是完整排列.
    current_indexes integer[];
    -- 提交主键排序后的结果, 重复或缺失会导致校验失败.
    submitted_indexes integer[];
    -- 按新顺序保存的动画 ID, 不对重复值去重.
    reordered_ids integer[];
    -- 成功重建的记录数.
    inserted_count integer;
BEGIN
    IF jsonb_typeof(expected_ids) IS DISTINCT FROM 'array'
        OR ordered_indexes IS NULL OR array_ndims(ordered_indexes) > 1 THEN
        RAISE SQLSTATE 'PT400' USING MESSAGE = '必须提交完整列表快照和一维索引排列';
    END IF;

    -- 与 set-ids 的覆盖事务串行化, 校验和重建之间不允许其他写入.
    LOCK TABLE public.ids IN ACCESS EXCLUSIVE MODE;
    SELECT COALESCE(jsonb_agg(jsonb_build_array("index", bgm_ani_id) ORDER BY "index"), '[]'::jsonb),
        COALESCE(array_agg("index" ORDER BY "index"), ARRAY[]::integer[])
    INTO current_ids, current_indexes
    FROM public.ids;
    IF expected_ids IS DISTINCT FROM current_ids THEN
        RAISE SQLSTATE 'PT409' USING MESSAGE = '动画 ID 列表已被其他操作修改, 请放弃本地调整并刷新后重试';
    END IF;

    SELECT COALESCE(array_agg(value ORDER BY value), ARRAY[]::integer[])
    INTO submitted_indexes
    FROM unnest(ordered_indexes) AS entry(value);
    IF submitted_indexes IS DISTINCT FROM current_indexes THEN
        RAISE SQLSTATE 'PT400' USING MESSAGE = '新顺序必须包含当前列表的每条记录且仅包含一次';
    END IF;

    SELECT array_agg(ids.bgm_ani_id ORDER BY ordering.position)
    INTO reordered_ids
    FROM unnest(ordered_indexes) WITH ORDINALITY AS ordering(old_index, position)
    JOIN public.ids ON ids."index" = ordering.old_index;

    -- identity 主键不能直接任意更新, 在同一事务内按新顺序重新编号.
    TRUNCATE public.ids RESTART IDENTITY;
    INSERT INTO public.ids (bgm_ani_id)
    SELECT value FROM unnest(reordered_ids) WITH ORDINALITY AS entry(value, position)
    ORDER BY position;
    GET DIAGNOSTICS inserted_count = ROW_COUNT;
    RETURN inserted_count;
END
$function$;

REVOKE ALL ON FUNCTION public.save_ids_order(jsonb, integer[]) FROM PUBLIC;
COMMENT ON FUNCTION public.save_ids_order(jsonb, integer[]) IS
    '校验完整旧快照和索引排列后保存默认顺序, 原子重建 index, 保留重复动画 ID';
COMMENT ON TABLE public.ids IS '按 index 保存默认顺序的 Bangumi 动画列表, 允许重复动画 ID';
COMMENT ON COLUMN public.ids."index" IS '当前列表主键, 覆盖导入或保存页面顺序时从 1 重新编号';
NOTIFY pgrst, 'reload schema';
COMMIT;
