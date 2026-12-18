
// servers/view_watch/src/api/ids-client.ts
// 查询完整动画 ID 视图并通过受限接口保存顺序和样式, 保护 bigint 精度.

import { IDS_BIGINT_FIELDS, IDS_FIELDS, type IdsPage, type IdsQuery, type IdsStyle, type ViewIdsRow } from "../models/ids.ts";
import { isRgbColor } from "../utils/color.ts";
import { responseError } from "./postgrest-client.ts";

/** 查询动画 ID 视图, 通过受限接口保存默认顺序和动画样式. */
export class IdsClient {
  /** 分批读取完整结果, 防止服务端行数上限导致重排遗漏记录. */
  async listAll(query: IdsQuery, signal: AbortSignal): Promise<IdsPage> {
    const items: ViewIdsRow[] = [];
    const indexes = new Set<number>();
    let total: number | null = null;
    do {
      const page = await this.listRange(query, items.length, signal);
      if (total !== null && total !== page.total) throw new Error("列表在加载期间发生变化, 请刷新后重试.");
      total = page.total;
      if ((!page.items.length && items.length < total) || items.length + page.items.length > total) {
        throw new Error("未能取得完整动画 ID 列表, 请刷新后重试.");
      }
      for (const row of page.items) {
        if (indexes.has(row.index)) throw new Error("列表顺序在加载期间发生变化, 请刷新后重试.");
        indexes.add(row.index);
        items.push(row);
      }
    } while (items.length < total);
    return { items, total };
  }

  /** 提交完整旧快照和新排列, 由数据库校验并原子重建 index. */
  async saveOrder(rows: readonly ViewIdsRow[]): Promise<void> {
    const response = await fetch("/rest/rpc/save_ids_order", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        expected_ids: rows.map((row) => [row.index, row.bgm_ani_id]).sort((left, right) => left[0] - right[0]),
        ordered_indexes: rows.map((row) => row.index),
      }),
    });
    if (!response.ok) throw await responseError(response);
    const count: unknown = await response.json();
    if (count !== rows.length) throw new Error("顺序保存结果与提交行数不一致, 请刷新核对.");
  }

  /** 提交旧样式快照与新值, 验证返回的动画身份和字段类型. */
  async saveStyle(original: IdsStyle, color: number | null, classification: string | null): Promise<IdsStyle> {
    const response = await fetch("/rest/rpc/save_bangumi_anime_style", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        target_bgm_ani_id: original.bgm_ani_id,
        expected_color: original.color,
        expected_class: original.class,
        new_color: color,
        new_class: classification,
      }),
    });
    if (!response.ok) throw await responseError(response);
    const style: unknown = await response.json();
    if (!isIdsStyle(style) || style.bgm_ani_id !== original.bgm_ani_id) {
      throw new Error("动画样式保存结果无效, 请刷新核对.");
    }
    return style;
  }

  /** 按实际接收数量推进读取范围, 保留数据库端的搜索和稳定排序. */
  private async listRange(query: IdsQuery, start: number, signal: AbortSignal): Promise<IdsPage> {
    const params = new URLSearchParams();
    params.set("select", IDS_FIELDS.map((field) => IDS_BIGINT_FIELDS.has(field) ? `${field}::text` : field).join(","));
    if (!IDS_FIELDS.includes(query.sort) || !["asc", "desc"].includes(query.direction)) throw new Error("无效排序.");
    if (!Number.isSafeInteger(query.page) || query.page < 0
      || ![20, 50, 100, 200, 500, 1000].includes(query.pageSize)) throw new Error("无效分页.");
    params.set("order", [...new Set([query.sort, "index"])]
      .map((field) => `${field}.${field === query.sort ? query.direction : "asc"}.nullslast`).join(","));
    const search = query.search.trim();
    if (search) {
      // LIKE 模式和 PostgREST 引号各解析一次反斜杠, 必须分层转义.
      const likePattern = `*${search.replace(/\\/g, "\\\\")}*`;
      const pattern = `"${likePattern.replace(/\\/g, "\\\\").replace(/"/g, '\\"')}"`;
      const filters = ["bgm_ani_title", "bgm_ani_title_cn", "ddp_ani_title", "mikan_rss_title"]
        .map((field) => `${field}.ilike.${pattern}`);
      if (/^\d+$/.test(search) && BigInt(search) <= 9223372036854775807n) {
        const id = BigInt(search).toString();
        filters.push(`ddp_ani_id.eq.${id}`);
        if (BigInt(search) <= 2147483647n) {
          filters.push(`index.eq.${id}`, `bgm_ani_id.eq.${id}`, `mikan_rss_id.eq.${id}`);
        }
      }
      params.set("or", `(${filters.join(",")})`);
    }
    if (!Number.isSafeInteger(start + 1000)) throw new Error("分页范围超出安全整数范围.");
    const response = await fetch(`/rest/view_ids?${params}`, {
      headers: { Range: `${start}-${start + 999}`, "Range-Unit": "items", Prefer: "count=exact" },
      signal,
    });
    if (!response.ok && response.status !== 416) throw await responseError(response);
    const match = response.headers.get("content-range")?.match(/\/(\d+)$/);
    if (!match || !Number.isSafeInteger(Number(match[1]))) throw new Error("PostgREST 未返回有效的精确记录总数.");
    const total = Number(match[1]);
    if (response.status === 416) return { items: [], total };
    const items: unknown = await response.json();
    if (!Array.isArray(items) || !items.every(isIdsRow)) throw new Error("PostgREST 返回的动画 ID 字段不符合视图契约.");
    return { items, total };
  }
}

/** 校验视图行类型, 拒绝缺失字段或丢失精度的 bigint 数据. */
function isIdsRow(value: unknown): value is ViewIdsRow {
  if (!value || typeof value !== "object") return false;
  const row = value as Record<string, unknown>;
  for (const field of IDS_FIELDS) {
    const cell = row[field];
    if (field === "index" || field === "bgm_ani_id" || field === "mikan_rss_id") {
      if (field === "mikan_rss_id" && cell === null) continue;
      if (typeof cell !== "number" || !Number.isInteger(cell)
        || cell < (field === "mikan_rss_id" ? 0 : 1) || cell > 2147483647) return false;
    } else if (field === "color") {
      if (!isRgbColor(cell)) return false;
    } else if (IDS_BIGINT_FIELDS.has(field)) {
      if (field === "ddp_ani_id" && cell === null) continue;
      if (typeof cell !== "string" || !/^(0|[1-9]\d*)$/.test(cell) || BigInt(cell) > 9223372036854775807n) return false;
    } else if (cell !== null && typeof cell !== "string") return false;
  }
  return true;
}

/** 校验受限样式接口返回值, 拒绝缺少字段或越界颜色. */
function isIdsStyle(value: unknown): value is IdsStyle {
  return value !== null && typeof value === "object" && "bgm_ani_id" in value
    && typeof value.bgm_ani_id === "number" && Number.isInteger(value.bgm_ani_id)
    && value.bgm_ani_id >= 0 && value.bgm_ani_id <= 2147483647
    && "color" in value && isRgbColor(value.color)
    && "class" in value && (value.class === null || typeof value.class === "string");
}
