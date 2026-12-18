
// servers/view_watch/src/ui/ids-page.ts
// 展示动画 ID 关联信息, 支持本地重排, 默认顺序保存和动画样式编辑.

import { IDS_FIELDS, type IdsQuery } from "../models/ids.ts";
import { IdsStore } from "../state/ids-store.ts";
import { colorHex } from "../utils/color.ts";
import { button, element, select } from "../utils/dom.ts";
import { columnResizer } from "./column-resizer.ts";
import { idsColorDialog } from "./ids-color-dialog.ts";
import { idsStyleCells } from "./ids-style-editor.ts";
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
  const orderMessage = element("span", "", "muted");
  orderMessage.setAttribute("role", "status");
  orderActions.append(saveOrder, orderMessage);
  toolbar.append(summary, controls, orderActions);
  controls.append(idsFilters(store), pagination(store));
  const table = idsTable(store, controls);
  content.append(toolbar, table);
  main.append(error, content);
  root.append(header, main);
  store.addEventListener("change", () => {
    status.textContent = store.writing ? "保存中" : store.error ? "连接异常" : store.loading ? "刷新中" : store.initialized ? "已连接" : "连接中";
    updated.textContent = `最近刷新 ${store.updatedAt?.toLocaleTimeString() ?? "-"}`;
    error.textContent = store.error ?? "";
    error.hidden = !store.error;
    summary.textContent = `筛选结果 ${store.page.total} 行 | 同类关联展示最小 ID, 计数包含全部关联`;
    refresh.disabled = store.loading || store.writing;
    saveOrder.disabled = !store.canSaveOrder;
    saveOrder.textContent = store.saving ? "保存中..." : "保存此顺序为默认";
    orderMessage.textContent = store.message ?? (store.query.search.trim()
      ? "搜索时仅查看结果, 清除搜索后可调整并保存完整顺序."
      : store.manualOrder ? "当前为手工排列, 可随时点击表头排序; 点击 index 表头恢复索引顺序."
        : "拖动行或按 Alt+上/下方向键调整顺序, 点击表头排序, 保存后 index 将重新编号.");
  });
  window.addEventListener("beforeunload", (event) => {
    if (store.writing || store.hasStyleChanges) {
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
    window.clearTimeout(timer);
    timer = window.setTimeout(() => {
      store.setQuery({ search: search.value, page: 0 });
      search.value = store.query.search;
      try { localStorage.setItem(searchKey, store.query.search); message.textContent = ""; }
      catch { message.textContent = "无法保存搜索内容, 设置仅在本次页面有效."; }
    }, 300);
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
    search.disabled = store.writing;
    sort.disabled = direction.disabled = store.loading || store.writing;
    pageSize.disabled = store.loading || store.writing;
    if (store.writing) {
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
  const colorDialog = idsColorDialog(store);
  /** 当前正在拖动的原始 index, 不从外部拖放内容接受行标识. */
  let dragged: number | null = null;
  const fields = IDS_FIELDS;
  const defaults = fields.map((field) => field === "index" ? 85
    : field === "color" ? 85 : field === "class" ? 180
    : field.includes("title") || field.endsWith("_update_at") ? 240
      : field.endsWith("_count") ? 180 : 150);
  const widths: number[] = [...defaults];
  const storageKey = "view-watch-ids-column-widths-v2";
  const message = element("span", "", "muted resize-message");
  message.setAttribute("aria-live", "polite");
  try {
    const current = localStorage.getItem(storageKey);
    const saved: unknown = JSON.parse(current ?? localStorage.getItem("view-watch-ids-column-widths-v1") ?? "null");
    if (saved !== null) {
      if (!Array.isArray(saved) || (saved.length !== widths.length && saved.length !== widths.length + 1
        && (current !== null || saved.length !== 16)) || !saved.every((width) =>
        typeof width === "number" && Number.isFinite(width) && width >= 50 && width <= 4000)) {
        message.textContent = "已忽略无效的列宽配置.";
      } else {
        // 旧版最后一列是操作列, 删除它时保留其余字段的用户列宽.
        const previous = saved.slice(0, widths.length);
        widths.splice(0, previous.length, ...previous);
      }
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
  fields.forEach((field, index) => {
    columns.append(element("col"));
    const cell = sortableHeader(field, field, store, {
      disabled: () => store.loading || store.writing,
      customOrder: () => store.manualOrder,
    });
    cell.scope = "col";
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
  section.append(scroll, colorDialog.element);
  controls.append(message);
  /** 移除拖放目标提示, 避免移动鼠标后遗留多条插入标记. */
  const clearDropTargets = (): void => {
    body.querySelectorAll(".ids-drop-before, .ids-drop-after").forEach((row) =>
      row.classList.remove("ids-drop-before", "ids-drop-after"));
  };
  /** 显示浏览器列表当前页的顺序, 拖动不直接修改数据库. */
  const render = (): void => {
    const active = document.activeElement;
    const focused = active instanceof HTMLInputElement && body.contains(active)
      ? { index: active.closest("tr")?.dataset.index, field: active.dataset.styleField,
        start: active.selectionStart, end: active.selectionEnd } : null;
    body.replaceChildren();
    table.setAttribute("aria-busy", String(store.loading));
    for (const row of store.page.items) {
      const tr = element("tr");
      tr.dataset.index = String(row.index);
      if (row.color !== null) tr.style.setProperty("--ids-row-background", colorHex(row.color));
      tr.draggable = store.canReorder;
      tr.tabIndex = store.canReorder ? 0 : -1;
      tr.setAttribute("aria-keyshortcuts", "Alt+ArrowUp Alt+ArrowDown");
      // 输入框中的选择和拖动不应触发行重排, 从其他单元格仍可拖动整行.
      tr.addEventListener("pointerdown", (event) => {
        tr.draggable = store.canReorder && !(event.target instanceof Element
          && event.target.closest("input, button, select, textarea, a"));
      });
      tr.addEventListener("keydown", (event) => {
        if (event.target !== tr || !store.canReorder || !event.altKey || !["ArrowUp", "ArrowDown"].includes(event.key)) return;
        event.preventDefault();
        if (store.moveBy(row.index, event.key === "ArrowUp" ? -1 : 1)) {
          // 移动会重建表格, 将键盘焦点恢复到同一记录的新行.
          body.querySelector<HTMLTableRowElement>(`tr[data-index="${row.index}"]`)?.focus();
        }
      });
      tr.addEventListener("dragstart", (event) => {
        if (event.target !== tr || !tr.draggable || !store.canReorder) { event.preventDefault(); return; }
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
        if (field === "color" || field === "class") continue;
        const value = row[field];
        const text = value === null ? "-" : String(value);
        const cell = element("td");
        const span = element("span", text, "truncate");
        span.title = text;
        cell.append(span);
        tr.append(cell);
      }
      tr.append(...idsStyleCells(row, store, colorDialog.open));
      body.append(tr);
    }
    if (!store.page.items.length) {
      const row = element("tr");
      const cell = element("td", store.error ? "加载失败, 请查看错误提示并重试."
        : store.loading && !store.initialized ? "正在加载..." : "没有符合条件的记录.", "empty");
      cell.colSpan = fields.length;
      row.append(cell);
      body.append(row);
    }
    if (focused?.index && focused.field) {
      const input = body.querySelector<HTMLInputElement>(`tr[data-index="${focused.index}"] input[data-style-field="${focused.field}"]`);
      if (input && !input.disabled) {
        input.focus({ preventScroll: true });
        if (input.type === "text" && focused.start !== null && focused.end !== null) {
          input.setSelectionRange(focused.start, focused.end);
        }
      }
    }
  };
  store.addEventListener("change", render);
  render();
  return section;
}
