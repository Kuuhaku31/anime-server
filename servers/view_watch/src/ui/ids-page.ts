
// servers/view_watch/src/ui/ids-page.ts
// 展示动画 ID 关联信息, 支持拖动重排并保存完整默认顺序.

import { IDS_FIELDS, type IdsQuery } from "../models/ids.ts";
import { IdsStore } from "../state/ids-store.ts";
import { button, element, select } from "../utils/dom.ts";
import { columnResizer } from "./column-resizer.ts";
import { pageNavigation } from "./page-navigation.ts";
import { pagination } from "./pagination.ts";
import { bindSortControls, sortableHeader } from "./table-sorting.ts";

/** 构建动画 ID 页面并开始首次查询. */
export function idsPage(root: HTMLElement): void {
  const store = new IdsStore();
  const header = element("header");
  const title = element("div");
  title.append(element("h1", "Anime Watch"), pageNavigation("/ids"));
  const actions = element("div", undefined, "header-actions");
  const status = element("span", "连接中", "status");
  const refresh = button("刷新", () => { void store.refresh(); });
  const updated = element("span", "最近刷新 -", "muted");
  actions.append(status, refresh, updated);
  header.append(title, actions);
  const main = element("main");
  const error = element("div", "", "error global-error");
  error.setAttribute("role", "alert");
  error.hidden = true;
  const content = element("div", undefined, "content");
  const toolbar = element("section", undefined, "toolbar panel");
  const summary = element("div", "", "summary");
  const controls = element("div", undefined, "toolbar-controls");
  const orderActions = element("div", undefined, "ids-order-controls");
  const saveOrder = button("保存此顺序为默认", () => { void store.saveOrder(); }, "primary");
  const discardOrder = button("放弃调整", () => { void store.discardOrder(); });
  const orderMessage = element("span", "", "muted");
  orderMessage.setAttribute("role", "status");
  orderActions.append(saveOrder, discardOrder, orderMessage);
  toolbar.append(summary, controls, orderActions);
  controls.append(idsFilters(store), pagination(store));
  const table = idsTable(store, controls);
  content.append(toolbar, table);
  main.append(error, content);
  root.append(header, main);
  store.addEventListener("change", () => {
    status.textContent = store.saving ? "保存中" : store.error ? "连接异常" : store.loading ? "刷新中" : store.initialized ? "已连接" : "连接中";
    updated.textContent = `最近刷新 ${store.updatedAt?.toLocaleTimeString() ?? "-"}`;
    error.textContent = store.error ?? "";
    error.hidden = !store.error;
    summary.textContent = `筛选结果 ${store.page.total} 行 | 同类关联展示最小 ID, 计数包含全部关联`;
    refresh.disabled = store.loading || store.saving || store.orderChanged;
    saveOrder.disabled = !store.canSaveOrder;
    saveOrder.textContent = store.saving ? "保存中..." : "保存此顺序为默认";
    discardOrder.hidden = !store.orderChanged;
    discardOrder.disabled = store.saving || store.loading;
    orderMessage.textContent = store.message ?? (store.query.search.trim()
      ? "搜索时仅查看结果, 清除搜索后可调整并保存完整顺序."
      : store.orderChanged ? "顺序尚未保存, 可继续翻页调整. 保存后 index 将从 1 重新编号."
        : "拖动行调整顺序, 或聚焦行内手柄后按 Alt+上/下方向键移动.");
  });
  window.addEventListener("beforeunload", (event) => {
    if (store.orderChanged || store.saving) {
      event.preventDefault();
      event.returnValue = "";
    }
  });
  void store.refresh();
}

/** 构建独立保存搜索内容和分页大小的查询控件. */
function idsFilters(store: IdsStore): HTMLElement {
  const filters = element("div", undefined, "filters");
  const search = element("input");
  search.type = "search";
  search.placeholder = "搜索标题或完整 ID";
  search.setAttribute("aria-label", "搜索动画 ID");
  const message = element("span", "", "muted");
  message.setAttribute("aria-live", "polite");
  const searchKey = "view-watch-ids-search";
  const pageSizeKey = "view-watch-ids-page-size";
  try {
    search.value = localStorage.getItem(searchKey) ?? "";
    store.query.search = search.value;
  } catch { message.textContent = "无法读取搜索设置."; }
  let timer = 0;
  search.addEventListener("input", () => {
    try { localStorage.setItem(searchKey, search.value); message.textContent = ""; }
    catch { message.textContent = "无法保存搜索内容, 设置仅在本次页面有效."; }
    window.clearTimeout(timer);
    timer = window.setTimeout(() => store.setQuery({ search: search.value, page: 0 }), 300);
  });
  filters.append(search);
  const sort = select("排序字段", IDS_FIELDS.map((field) => [field, field]),
    (value) => store.setQuery({ sort: value as IdsQuery["sort"], page: 0 }));
  const direction = select("排序方向", [["asc", "升序"], ["desc", "降序"]],
    (value) => store.setQuery({ direction: value as IdsQuery["direction"], page: 0 }));
  bindSortControls(store, sort, direction);
  filters.append(sort, direction);
  const sizes = [20, 50, 100, 200, 500, 1000];
  const pageSize = select("每页数量", sizes.map((size) => [String(size), `${size} 行`]), (value) => {
    try { localStorage.setItem(pageSizeKey, value); message.textContent = ""; }
    catch { message.textContent = "无法保存每页数量, 设置仅在本次页面有效."; }
    store.setQuery({ pageSize: Number(value), page: 0 });
  });
  try {
    const saved = localStorage.getItem(pageSizeKey);
    if (saved !== null && sizes.includes(Number(saved))) store.query.pageSize = Number(saved);
    else if (saved !== null) message.textContent = "已忽略无效的每页数量设置.";
  } catch { message.textContent = "无法读取每页数量设置."; }
  pageSize.value = String(store.query.pageSize);
  filters.append(pageSize, message);
  store.addEventListener("change", () => {
    search.disabled = sort.disabled = direction.disabled = store.orderChanged || store.saving;
    pageSize.disabled = store.loading || store.saving;
    if (store.orderChanged || store.saving) {
      window.clearTimeout(timer);
      search.value = store.query.search;
    }
  });
  return filters;
}

/** 创建按 index 区分重复动画的可重排表格, 保持既有字段列顺序. */
function idsTable(store: IdsStore, controls: HTMLElement): HTMLElement {
  const section = element("section", undefined, "panel table-panel ids-table-panel");
  const scroll = element("div", undefined, "table-scroll");
  const table = element("table");
  table.setAttribute("aria-label", "动画 ID 关联列表");
  const columns = element("colgroup");
  const head = element("thead");
  const heading = element("tr");
  const body = element("tbody");
  /** 当前正在拖动的原始 index, 不从外部拖放内容接受行标识. */
  let dragged: number | null = null;
  const defaults = IDS_FIELDS.map((field) => field === "index" ? 85
    : field.includes("title") || field.endsWith("_update_at") ? 240
      : field.endsWith("_count") ? 180 : 150);
  const widths: number[] = [...defaults];
  const storageKey = "view-watch-ids-column-widths-v1";
  const message = element("span", "", "muted resize-message");
  message.setAttribute("aria-live", "polite");
  try {
    const saved: unknown = JSON.parse(localStorage.getItem(storageKey) ?? "null");
    if (saved !== null) {
      if (!Array.isArray(saved) || saved.length !== widths.length || !saved.every((width) =>
        typeof width === "number" && Number.isFinite(width) && width >= 50 && width <= 4000)) {
        message.textContent = "已忽略无效的列宽配置.";
      } else widths.splice(0, widths.length, ...saved);
    }
  } catch { message.textContent = "无法读取列宽设置."; }
  const handles: HTMLElement[] = [];
  /** 同步可访问手柄状态, 列宽及横向滚动范围. */
  const updateWidths = (): void => {
    widths.forEach((width, index) => {
      const column = columns.children[index] as HTMLTableColElement;
      column.style.width = `${width}px`;
      handles[index].setAttribute("aria-valuenow", String(Math.round(width)));
    });
    table.style.width = `${widths.reduce((total, width) => total + width, 0)}px`;
  };
  /** 保存当前列宽并明确显示浏览器存储错误. */
  const saveWidths = (): void => {
    try { localStorage.setItem(storageKey, JSON.stringify(widths)); message.textContent = ""; }
    catch { message.textContent = "无法保存列宽, 设置仅在本次页面有效."; }
  };
  IDS_FIELDS.forEach((field, index) => {
    columns.append(element("col"));
    const cell = sortableHeader(field, field, store, {
      disabled: () => store.orderChanged || store.saving,
      customOrder: () => store.orderChanged,
    });
    cell.title = field;
    const handle = columnResizer(field, widths, index, defaults[index], updateWidths, saveWidths);
    handles.push(handle);
    cell.append(handle);
    heading.append(cell);
  });
  updateWidths();
  head.append(heading);
  table.append(columns, head, body);
  scroll.append(table);
  section.append(scroll);
  controls.append(message);
  /** 移除拖放目标提示, 避免移动鼠标后遗留多条插入标记. */
  const clearDropTargets = (): void => {
    body.querySelectorAll(".ids-drop-before, .ids-drop-after").forEach((row) =>
      row.classList.remove("ids-drop-before", "ids-drop-after"));
  };
  /** 显示当前分页的草稿顺序, 拖动不直接修改数据库. */
  const render = (): void => {
    body.replaceChildren();
    table.setAttribute("aria-busy", String(store.loading));
    for (const row of store.page.items) {
      const tr = element("tr");
      tr.dataset.index = String(row.index);
      tr.draggable = store.canReorder;
      tr.addEventListener("dragstart", (event) => {
        if (!store.canReorder) { event.preventDefault(); return; }
        dragged = row.index;
        tr.classList.add("ids-dragging");
        if (event.dataTransfer) {
          event.dataTransfer.effectAllowed = "move";
          event.dataTransfer.setData("text/plain", String(row.index));
        }
      });
      tr.addEventListener("dragover", (event) => {
        if (dragged === null || !store.canReorder) return;
        event.preventDefault();
        if (event.dataTransfer) event.dataTransfer.dropEffect = "move";
        clearDropTargets();
        if (dragged === row.index) return;
        const bounds = tr.getBoundingClientRect();
        tr.classList.add(event.clientY >= bounds.top + bounds.height / 2 ? "ids-drop-after" : "ids-drop-before");
      });
      tr.addEventListener("dragleave", (event) => {
        if (!(event.relatedTarget instanceof Node) || !tr.contains(event.relatedTarget)) {
          tr.classList.remove("ids-drop-before", "ids-drop-after");
        }
      });
      tr.addEventListener("drop", (event) => {
        if (dragged === null) return;
        event.preventDefault();
        const index = dragged;
        dragged = null;
        clearDropTargets();
        const bounds = tr.getBoundingClientRect();
        store.moveRow(index, row.index, event.clientY >= bounds.top + bounds.height / 2);
      });
      tr.addEventListener("dragend", () => {
        dragged = null;
        tr.classList.remove("ids-dragging");
        clearDropTargets();
      });
      for (const field of IDS_FIELDS) {
        const value = row[field];
        const text = value === null ? "-" : String(value);
        const cell = element("td");
        if (field === "index") {
          const handle = element("button", "↕", "row-drag-handle");
          handle.type = "button";
          handle.disabled = !store.canReorder;
          handle.draggable = store.canReorder;
          handle.title = "拖动调整顺序, 或按 Alt+上/下方向键逐行移动.";
          handle.setAttribute("aria-label", `调整 index ${row.index} 的顺序`);
          handle.setAttribute("aria-keyshortcuts", "Alt+ArrowUp Alt+ArrowDown");
          handle.addEventListener("keydown", (event) => {
            if (!event.altKey || !["ArrowUp", "ArrowDown"].includes(event.key)) return;
            event.preventDefault();
            if (store.moveBy(row.index, event.key === "ArrowUp" ? -1 : 1)) {
              body.querySelector<HTMLButtonElement>(`tr[data-index="${row.index}"] .row-drag-handle`)?.focus();
            }
          });
          cell.append(handle);
        }
        const span = element("span", text, "truncate");
        span.title = text;
        cell.append(span);
        tr.append(cell);
      }
      body.append(tr);
    }
    if (!store.page.items.length) {
      const row = element("tr");
      const cell = element("td", store.error ? "加载失败, 请查看错误提示并重试."
        : store.loading && !store.initialized ? "正在加载..." : "没有符合条件的记录.", "empty");
      cell.colSpan = IDS_FIELDS.length;
      row.append(cell);
      body.append(row);
    }
  };
  store.addEventListener("change", render);
  render();
  return section;
}
