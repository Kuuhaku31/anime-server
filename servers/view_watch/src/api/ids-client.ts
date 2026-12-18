
// servers/view_watch/src/api/ids-client.ts
// 只读查询动画 ID 视图, 显式限定字段顺序并保护 bigint 精度.

import { IDS_BIGINT_FIELDS, IDS_FIELDS, type IdsPage, type IdsQuery, type ViewIdsRow } from "../models/ids.ts";
import { responseError } from "./postgrest-client.ts";

/** 查询动画 ID 视图, 不提供任何写入接口. */
export class IdsClient {
  /** 获取稳定排序的一页记录和精确总数. */
  async list(query: IdsQuery, signal: AbortSignal): Promise<IdsPage> {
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
    const start = query.page * query.pageSize;
    if (!Number.isSafeInteger(start + query.pageSize)) throw new Error("分页范围超出安全整数范围.");
    const response = await fetch(`/rest/view_ids?${params}`, {
      headers: { Range: `${start}-${start + query.pageSize - 1}`, "Range-Unit": "items", Prefer: "count=exact" },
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
    } else if (IDS_BIGINT_FIELDS.has(field)) {
      if (field === "ddp_ani_id" && cell === null) continue;
      if (typeof cell !== "string" || !/^(0|[1-9]\d*)$/.test(cell) || BigInt(cell) > 9223372036854775807n) return false;
    } else if (cell !== null && typeof cell !== "string") return false;
  }
  return true;
}
