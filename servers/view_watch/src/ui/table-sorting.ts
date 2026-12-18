
// servers/view_watch/src/ui/table-sorting.ts
// 统一三个表格的表头排序交互, 方向提示和下拉框状态.

import { button, element } from "../utils/dom.ts";

/** 创建可通过点击或键盘切换排序的表头, 切换字段时从升序第一页开始. */
export function sortableHeader<Field extends string>(
  label: string, field: NoInfer<Field>, store: SortingStore<Field>,
  options: HeaderSortOptions = {},
): HTMLTableCellElement {
  const cell = element("th");
  cell.scope = "col";
  const control = button("", () => store.setQuery({
    sort: field,
    direction: !options.customOrder?.() && store.query.sort === field && store.query.direction === "asc" ? "desc" : "asc",
    page: 0,
  }), "column-sort");
  const indicator = element("span", "", "sort-indicator");
  indicator.setAttribute("aria-hidden", "true");
  control.append(element("span", label, "column-title"), indicator);
  cell.append(control);

  /** 同步当前字段排序的方向和无障碍状态, 手工排列时不标记已排序字段. */
  const update = (): void => {
    const custom = options.customOrder?.() ?? false;
    const current = !custom && store.query.sort === field;
    const ascending = store.query.direction === "asc";
    control.disabled = options.disabled?.() ?? false;
    cell.setAttribute("aria-sort", current ? ascending ? "ascending" : "descending" : "none");
    indicator.textContent = current ? ascending ? "↑" : "↓" : "↕";
    control.title = `${label}: ${current ? `当前${ascending ? "升序" : "降序"}, ` : ""}点击按${current && ascending ? "降序" : "升序"}排序`;
    control.setAttribute("aria-label", control.title);
  };
  store.addEventListener("change", update);
  update();
  return cell;
}

/** 让现有排序下拉框跟随表头操作和查询状态变化, 不触发额外请求. */
export function bindSortControls<Field extends string>(
  store: SortingStore<Field>, field: HTMLSelectElement, direction: HTMLSelectElement,
): void {
  /** 同步控件值, 保持表头和下拉框使用同一查询状态. */
  const update = (): void => {
    field.value = store.query.sort;
    direction.value = store.query.direction;
  };
  store.addEventListener("change", update);
  update();
}

/** 页面可选的排序锁定和手工排列状态. */
interface HeaderSortOptions {
  /** 是否因正在加载或提交而暂停字段排序. */ disabled?: () => boolean;
  /** 是否正在显示不对应字段排序的手工排列. */ customOrder?: () => boolean;
}

/** 排序控件依赖的最小查询和事件接口. */
interface SortingStore<Field extends string> extends EventTarget {
  /** 当前排序条件. */
  query: {
    /** 当前字段排序所使用的列. */ sort: Field;
    /** 当前字段排序所使用的方向. */ direction: "asc" | "desc";
  };
  /** 更新排序并重置当前页. */
  setQuery(change: {
    /** 新排序字段, 类型仅从当前查询推断而不从部分更新方法扩大. */ sort: NoInfer<Field>;
    /** 新排序方向. */ direction: "asc" | "desc";
    /** 从零开始的页码. */ page: number;
  }): void;
}
