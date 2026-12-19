
// servers/view_watch/src/ui/ids-page.ts
// 展示动画 ID 关联信息, 支持多选与行列重排, 浏览器列布局和动画样式编辑.

import { IDS_FIELDS, type IdsQuery } from "../models/ids.ts";
import { IdsStore } from "../state/ids-store.ts";
import { colorHex } from "../utils/color.ts";
import { button, element, select } from "../utils/dom.ts";
import { columnResizer } from "./column-resizer.ts";
import { idsColorDialog } from "./ids-color-dialog.ts";
import { finishIdsClassEditing, idsStyleCells } from "./ids-style-editor.ts";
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
  summary.setAttribute("aria-live", "polite");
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
  /** 显示完整筛选结果和跨页选择数量, 选择变化不重建表格. */
  const updateSummary = (): void => {
    summary.textContent = `筛选结果 ${store.page.total} 行 | 已选 ${store.selected.size} 行 | 同类关联展示最小 ID, 计数包含全部关联`;
  };
  store.addEventListener("selectionchange", updateSummary);
  store.addEventListener("change", () => {
    status.textContent = store.writing ? "保存中" : store.error ? "连接异常" : store.loading ? "刷新中" : store.initialized ? "已连接" : "连接中";
    updated.textContent = `最近刷新 ${store.updatedAt?.toLocaleTimeString() ?? "-"}`;
    error.textContent = store.error ?? "";
    error.hidden = !store.error;
    updateSummary();
    refresh.disabled = store.loading || store.writing;
    saveOrder.disabled = !store.canSaveOrder;
    saveOrder.textContent = store.saving ? "保存中..." : "保存此顺序为默认";
    orderMessage.textContent = store.message ?? (store.query.search.trim()
      ? "搜索时仅查看结果, 清除搜索后可调整并保存完整顺序."
      : store.manualOrder ? "当前为手工排列, 可随时点击表头排序; 点击 index 表头恢复索引顺序."
        : "Ctrl/Cmd 多选, Shift 连选, 拖动或按 Alt+上/下移动所选行; 保存后 index 重新编号.");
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

/** 创建可独立重排行列的表格, 列布局不改变数据库字段与记录顺序. */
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
  /** 阻止行拖放完成后的鼠标点击将多行选择缩减为单行. */
  let suppressRowClick = false;
  const fields = IDS_FIELDS;
  const columnOrder: IdsQuery["sort"][] = [...fields];
  const columnOrderKey = "view-watch-ids-column-order-v1";
  const columnMessage = element("span", "", "muted resize-message");
  columnMessage.setAttribute("aria-live", "polite");
  try {
    const saved: unknown = JSON.parse(localStorage.getItem(columnOrderKey) ?? "null");
    if (saved !== null) {
      if (!Array.isArray(saved) || saved.length !== fields.length || new Set(saved).size !== fields.length
        || !saved.every((field): field is IdsQuery["sort"] => fields.some((known) => known === field))) {
        columnMessage.textContent = "已忽略无效的列顺序配置.";
      } else columnOrder.splice(0, columnOrder.length, ...saved);
    }
  } catch { columnMessage.textContent = "无法读取列顺序设置."; }
  /** 只接受本表头发起的列拖动, 与行拖动及外部拖放相互隔离. */
  let draggedColumn: IdsQuery["sort"] | null = null;
  /** 阻止拖放结束时可能产生的鼠标点击误触发表头排序. */
  let suppressColumnClick = false;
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
  // 列宽与手柄始终按规范字段索引保存, 显示换序只移动对应 DOM 节点.
  const columnElements = fields.map(() => element("col"));
  const headerElements: HTMLTableCellElement[] = [];
  const handles: HTMLElement[] = [];
  /** 同步可访问手柄状态, 列宽及横向滚动范围. */
  const updateWidths = (): void => {
    widths.forEach((width, index) => {
      columnElements[index].style.width = `${width}px`;
      handles[index].setAttribute("aria-valuenow", String(Math.round(width)));
    });
    table.style.width = `${widths.reduce((total, width) => total + width, 0)}px`;
  };
  /** 保存当前列宽并明确显示浏览器存储错误. */
  const saveWidths = (): void => {
    try { localStorage.setItem(storageKey, JSON.stringify(widths)); message.textContent = ""; }
    catch { message.textContent = "无法保存列宽, 设置仅在本次页面有效."; }
  };
  /** 按浏览器偏好同步表头与列宽节点, 不改动规范字段索引. */
  const updateColumnOrder = (): void => {
    for (const field of columnOrder) {
      const index = fields.indexOf(field);
      columns.append(columnElements[index]);
      heading.append(headerElements[index]);
    }
  };
  /** 清除列插入标记, 不影响表体中的行拖放提示. */
  const clearColumnTargets = (): void => {
    heading.querySelectorAll(".ids-column-before, .ids-column-after").forEach((cell) =>
      cell.classList.remove("ids-column-before", "ids-column-after"));
  };
  heading.addEventListener("pointerdown", () => { suppressColumnClick = false; }, true);
  heading.addEventListener("click", (event) => {
    if (!suppressColumnClick || event.detail === 0) return;
    event.preventDefault();
    event.stopPropagation();
  }, true);
  fields.forEach((field, index) => {
    const cell = sortableHeader(field, field, store, {
      disabled: () => store.loading || store.writing,
      customOrder: () => store.manualOrder,
    });
    cell.scope = "col";
    cell.dataset.field = field;
    cell.title = `${field}: 拖动调整列顺序, 点击排序`;
    cell.addEventListener("pointerdown", (event) => {
      cell.draggable = !store.loading && !store.writing && !(event.target instanceof Element
        && event.target.closest(".column-resizer"));
    });
    cell.addEventListener("dragstart", (event) => {
      if (event.target !== cell || !cell.draggable || store.loading || store.writing) {
        event.preventDefault();
        return;
      }
      draggedColumn = field;
      suppressColumnClick = true;
      cell.classList.add("ids-column-dragging");
      if (event.dataTransfer) {
        event.dataTransfer.effectAllowed = "move";
        event.dataTransfer.setData("text/plain", field);
      }
    });
    cell.addEventListener("dragover", (event) => {
      if (draggedColumn === null || store.loading || store.writing) return;
      event.preventDefault();
      if (event.dataTransfer) event.dataTransfer.dropEffect = "move";
      clearColumnTargets();
      if (draggedColumn === field) return;
      const bounds = cell.getBoundingClientRect();
      cell.classList.add(event.clientX >= bounds.left + bounds.width / 2 ? "ids-column-after" : "ids-column-before");
    });
    cell.addEventListener("dragleave", (event) => {
      if (!(event.relatedTarget instanceof Node) || !cell.contains(event.relatedTarget)) {
        cell.classList.remove("ids-column-before", "ids-column-after");
      }
    });
    cell.addEventListener("drop", (event) => {
      if (draggedColumn === null) return;
      event.preventDefault();
      const source = draggedColumn;
      draggedColumn = null;
      clearColumnTargets();
      headerElements.forEach((header) => header.classList.remove("ids-column-dragging"));
      if (source === field || store.loading || store.writing) return;
      const bounds = cell.getBoundingClientRect();
      const after = event.clientX >= bounds.left + bounds.width / 2;
      columnOrder.splice(columnOrder.indexOf(source), 1);
      columnOrder.splice(columnOrder.indexOf(field) + (after ? 1 : 0), 0, source);
      updateColumnOrder();
      render();
      try { localStorage.setItem(columnOrderKey, JSON.stringify(columnOrder)); columnMessage.textContent = ""; }
      catch { columnMessage.textContent = "无法保存列顺序, 设置仅在本次页面有效."; }
    });
    cell.addEventListener("dragend", () => {
      draggedColumn = null;
      cell.classList.remove("ids-column-dragging");
      clearColumnTargets();
    });
    const handle = columnResizer(field, widths, index, defaults[index], updateWidths, saveWidths);
    handles.push(handle);
    cell.append(handle);
    headerElements.push(cell);
  });
  updateColumnOrder();
  updateWidths();
  head.append(heading);
  table.append(columns, head, body);
  scroll.append(table);
  section.append(scroll, colorDialog.element);
  controls.append(message, columnMessage);
  /** 移除拖放目标提示, 避免移动鼠标后遗留多条插入标记. */
  const clearDropTargets = (): void => {
    body.querySelectorAll(".ids-drop-before, .ids-drop-after").forEach((row) =>
      row.classList.remove("ids-drop-before", "ids-drop-after"));
  };
  /** 仅更新选择标记, 保留原始背景色及正在拖动或编辑的 DOM 节点. */
  const updateSelection = (): void => {
    for (const row of body.rows) {
      if (row.dataset.index) row.setAttribute("aria-selected", String(store.selected.has(Number(row.dataset.index))));
    }
  };
  /** 选择其他记录前完成当前分类保存, 失败时仍停留在原编辑器. */
  const selectRow = async (index: number, toggle: boolean, range: boolean): Promise<void> => {
    if (!await finishIdsClassEditing(store)) return;
    if (store.selectRow(index, toggle, range)) {
      body.querySelector<HTMLTableRowElement>(`tr[data-index="${index}"]`)?.focus({ preventScroll: true });
    }
  };
  /** 清理整组选中行的拖动反馈, 自身落点或取消拖动时也不会残留样式. */
  const clearRowDrag = (): void => {
    dragged = null;
    body.querySelectorAll(".ids-dragging").forEach((row) => row.classList.remove("ids-dragging"));
    clearDropTargets();
  };
  body.addEventListener("pointerdown", () => { suppressRowClick = false; }, true);
  body.addEventListener("click", (event) => {
    if (!suppressRowClick || event.detail === 0) return;
    event.preventDefault();
    event.stopPropagation();
  }, true);
  /** 显示浏览器列表当前页的顺序, 拖动不直接修改数据库. */
  const render = (): void => {
    const active = document.activeElement;
    const focused = active instanceof HTMLInputElement && body.contains(active)
      ? { index: active.closest("tr")?.dataset.index, field: active.dataset.styleField,
        start: active.selectionStart, end: active.selectionEnd } : null;
    clearRowDrag();
    body.replaceChildren();
    table.setAttribute("aria-busy", String(store.loading));
    headerElements.forEach((cell) => { cell.draggable = !store.loading && !store.writing; });
    for (const row of store.page.items) {
      const tr = element("tr");
      tr.dataset.index = String(row.index);
      if (row.color !== null) tr.style.setProperty("--ids-row-background", colorHex(row.color));
      tr.draggable = store.canReorder;
      tr.tabIndex = store.canSelect ? 0 : -1;
      tr.setAttribute("aria-keyshortcuts", "Enter Space Escape Alt+ArrowUp Alt+ArrowDown");
      // 输入框中的选择和拖动不应触发行重排, 从其他单元格仍可拖动整行.
      tr.addEventListener("pointerdown", (event) => {
        const interactive = event.target instanceof Element && event.target.closest("input, button, select, textarea, a");
        const active = document.activeElement;
        const editingClass = active instanceof HTMLInputElement && !active.readOnly && active.dataset.styleField === "class";
        tr.draggable = store.canReorder && !interactive && !editingClass;
        // 暂缓分类失焦重绘, 让随后单击能够先保存分类再完成行选择.
        if (event.button === 0 && !interactive && editingClass) event.preventDefault();
      });
      tr.addEventListener("click", (event) => {
        if (!store.canSelect || (event.target instanceof Element
          && event.target.closest("input, button, select, textarea, a"))) return;
        event.preventDefault();
        void selectRow(row.index, event.ctrlKey || event.metaKey, event.shiftKey);
      });
      tr.addEventListener("keydown", (event) => {
        if (event.target !== tr || !store.canSelect || dragged !== null) return;
        if (event.key === "Escape") {
          event.preventDefault();
          store.clearSelection();
          return;
        }
        if (!event.altKey && ["Enter", " "].includes(event.key)) {
          event.preventDefault();
          void selectRow(row.index, event.ctrlKey || event.metaKey, event.shiftKey);
          return;
        }
        if (!store.canReorder || !event.altKey || !["ArrowUp", "ArrowDown"].includes(event.key)) return;
        event.preventDefault();
        if (store.moveBy(row.index, event.key === "ArrowUp" ? -1 : 1)) {
          // 移动会重建表格, 将键盘焦点恢复到同一记录的新行.
          body.querySelector<HTMLTableRowElement>(`tr[data-index="${row.index}"]`)?.focus();
        }
      });
      tr.addEventListener("dragstart", (event) => {
        if (event.target !== tr || !tr.draggable || !store.canReorder) { event.preventDefault(); return; }
        if (!store.selected.has(row.index) && !store.selectRow(row.index)) { event.preventDefault(); return; }
        dragged = row.index;
        suppressRowClick = true;
        for (const selected of body.rows) {
          selected.classList.toggle("ids-dragging", store.selected.has(Number(selected.dataset.index)));
        }
        if (event.dataTransfer) {
          event.dataTransfer.effectAllowed = "move";
          event.dataTransfer.setData("text/plain", String(row.index));
        }
      });
      tr.addEventListener("dragover", (event) => {
        if (dragged === null || !store.canReorder) return;
        event.preventDefault();
        if (event.dataTransfer) event.dataTransfer.dropEffect = store.selected.has(row.index) ? "none" : "move";
        clearDropTargets();
        if (store.selected.has(row.index)) return;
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
        const bounds = tr.getBoundingClientRect();
        clearRowDrag();
        if (store.moveRow(index, row.index, event.clientY >= bounds.top + bounds.height / 2)) {
          body.querySelector<HTMLTableRowElement>(`tr[data-index="${index}"]`)?.focus({ preventScroll: true });
        }
      });
      tr.addEventListener("dragend", clearRowDrag);
      const [colorCell, classCell] = idsStyleCells(row, store, colorDialog.open);
      for (const field of columnOrder) {
        const cell = field === "color" ? colorCell : field === "class" ? classCell : element("td");
        cell.dataset.field = field;
        if (field !== "color" && field !== "class") {
          const value = row[field];
          const text = value === null ? "-" : String(value);
          const span = element("span", text, "truncate");
          span.title = text;
          cell.append(span);
        }
        tr.append(cell);
      }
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
    updateSelection();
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
  store.addEventListener("selectionchange", updateSelection);
  render();
  return section;
}
