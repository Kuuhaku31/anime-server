
// servers/view_watch/src/state/ids-store.ts
// 管理完整动画 ID 列表, 多行选择与本地排列, 以及按动画共享的样式编辑.

import { IdsClient } from "../api/ids-client.ts";
import { IDS_BIGINT_FIELDS, IDS_FIELDS, type IdsPage, type IdsQuery, type IdsStyleDraft, type ViewIdsRow } from "../models/ids.ts";
import { colorHex, parseColor } from "../utils/color.ts";

/** 保存动画 ID 页面的独立查询和加载状态. */
export class IdsStore extends EventTarget {
  /** 当前搜索, 排序和分页参数. */
  query: IdsQuery = { search: "", sort: "index", direction: "asc", page: 0, pageSize: 100 };
  /** 当前页记录和总数. */
  page: IdsPage = { items: [], total: 0 };
  /** 上次成功查询时间. */
  updatedAt: Date | null = null;
  /** 当前请求错误. */
  error: string | null = null;
  /** 是否正在加载. */
  loading = false;
  /** 是否完成首次成功查询. */
  initialized = false;
  /** 是否正在提交默认顺序. */
  saving = false;
  /** 当前是否为手工排列, 不对应任何表头排序方向. */
  manualOrder = false;
  /** 顺序操作的可见反馈. */
  message: string | null = null;
  /** 按原始 index 保存选中记录, 重复动画仍可独立选择并跨页保留. */
  readonly selected = new Set<number>();
  /** 按 Bangumi ID 共享的字段草稿, 与列表排列状态相互独立. */
  readonly styleDrafts = new Map<number, IdsStyleDraft>();

  /** 是否正在提交顺序或动画样式, 防止请求期间发生互相覆盖. */
  get writing(): boolean {
    return this.saving || [...this.styleDrafts.values()].some((draft) => draft.saving);
  }

  /** 是否有实际修改的样式字段, 仅这些编辑需要离开或重新读取确认. */
  get hasStyleChanges(): boolean {
    return [...this.styleDrafts.values()].some((draft) => draft.dirty);
  }

  /** 只有已成功加载且未在提交的列表可以选择记录. */
  get canSelect(): boolean {
    return this.current && !this.loading && !this.writing;
  }

  /** 仅完整且未筛选的最新快照允许修改顺序. */
  get canReorder(): boolean {
    return this.canSelect && !this.query.search.trim();
  }

  /** 非空完整列表可以把当前显示顺序保存为默认值. */
  get canSaveOrder(): boolean {
    return this.canReorder && this.rows.length > 0;
  }

  /** 搜索变化时重新读取, 排序和分页直接作用于浏览器中的完整列表. */
  setQuery(change: Partial<IdsQuery>): void {
    const query = { ...this.query, ...change };
    const searchChanged = query.search !== this.query.search;
    const sortChanged = query.sort !== this.query.sort || query.direction !== this.query.direction
      || (this.manualOrder && (change.sort !== undefined || change.direction !== undefined));
    if (this.writing) {
      this.error = "正在保存, 请等待请求完成.";
      this.notify();
      return;
    }
    if (!IDS_FIELDS.includes(query.sort) || !["asc", "desc"].includes(query.direction)) {
      this.error = "无效排序.";
      this.notify();
      return;
    }
    if (!Number.isSafeInteger(query.page) || query.page < 0
      || ![20, 50, 100, 200, 500, 1000].includes(query.pageSize)) {
      this.error = "无效分页.";
      this.notify();
      return;
    }
    if (!searchChanged && this.current) {
      if (sortChanged) {
        try {
          this.rows = sortRows(this.rows, query);
        } catch (error) {
          this.error = `排序失败: ${error instanceof Error ? error.message : String(error)}`;
          this.notify();
          return;
        }
        this.manualOrder = false;
        this.message = null;
        this.error = null;
      }
      this.query = query;
      this.showPage();
      this.notify();
    } else {
      if (!this.confirmStyleReload()) return;
      this.query = query;
      this.message = null;
      void this.load();
    }
  }

  /** 重新读取服务器列表, 保存请求执行期间禁止刷新. */
  async refresh(): Promise<boolean> {
    if (this.writing) {
      this.error = "正在保存, 请等待请求完成.";
      this.notify();
      return false;
    }
    if (!this.confirmStyleReload()) return false;
    this.message = null;
    return this.load();
  }

  /** 单选或切换选择, Shift 范围使用当前完整排列, 组合修饰键追加范围. */
  selectRow(index: number, toggle = false, range = false): boolean {
    if (!this.canSelect) {
      this.error = "请等待列表加载或保存完成后再选择记录.";
      this.notify();
      return false;
    }
    const position = this.rows.findIndex((row) => row.index === index);
    if (position < 0) {
      this.error = "待选择的记录已不在当前列表中, 请刷新核对.";
      this.notify();
      return false;
    }
    const anchor = this.rows.findIndex((row) => row.index === this.selectionAnchor);
    if (range && anchor >= 0) {
      if (!toggle) this.selected.clear();
      for (let offset = Math.min(anchor, position); offset <= Math.max(anchor, position); offset++) {
        this.selected.add(this.rows[offset].index);
      }
    } else {
      if (toggle && this.selected.has(index)) this.selected.delete(index);
      else {
        if (!toggle) this.selected.clear();
        this.selected.add(index);
      }
      this.selectionAnchor = index;
    }
    // 选择变化不重建行节点, 避免拖动起点被移除或打断字段焦点.
    this.dispatchEvent(new Event("selectionchange"));
    return true;
  }

  /** 清除选择及范围锚点, 不改变列表顺序或字段草稿. */
  clearSelection(): void {
    this.selected.clear();
    this.selectionAnchor = null;
    this.dispatchEvent(new Event("selectionchange"));
  }

  /** 将来源行所属的选择整体移到目标前后, 保持选中与未选中记录各自的相对顺序. */
  moveRow(index: number, target: number, after: boolean): boolean {
    if (!this.canReorder) {
      this.error = "请先清除搜索并等待完整列表加载后再调整顺序.";
      this.notify();
      return false;
    }
    const from = this.rows.findIndex((row) => row.index === index);
    const to = this.rows.findIndex((row) => row.index === target);
    if (from < 0 || to < 0) {
      this.error = "待移动的记录已不在当前列表中, 请刷新核对.";
      this.notify();
      return false;
    }
    const indexes = this.selected.has(index) ? this.selected : new Set([index]);
    if (indexes.has(target)) return false;
    const moving = this.rows.filter((row) => indexes.has(row.index));
    const remaining = this.rows.filter((row) => !indexes.has(row.index));
    const position = remaining.findIndex((row) => row.index === target) + (after ? 1 : 0);
    const reordered = [...remaining.slice(0, position), ...moving, ...remaining.slice(position)];
    if (reordered.every((row, offset) => row.index === this.rows[offset].index)) return false;
    this.rows = reordered;
    if (!this.selected.has(index)) this.selectionAnchor = index;
    this.selected.clear();
    for (const row of moving) this.selected.add(row.index);
    this.manualOrder = true;
    this.query.page = Math.floor((position + moving.findIndex((row) => row.index === index)) / this.query.pageSize);
    this.error = null;
    this.message = null;
    this.showPage();
    this.notify();
    return true;
  }

  /** 将选择整体移过前后相邻的未选中行, 越过分页边界时保持来源行可见. */
  moveBy(index: number, direction: -1 | 1): boolean {
    let position = this.rows.findIndex((row) => row.index === index);
    if (position < 0) {
      this.error = "待移动的记录已不在当前列表中, 请刷新核对.";
      this.notify();
      return false;
    }
    if (this.selected.has(index)) {
      this.rows.forEach((row, offset) => {
        if (this.selected.has(row.index)) {
          position = direction < 0 ? Math.min(position, offset) : Math.max(position, offset);
        }
      });
    }
    const target = this.rows[position + direction];
    if (!target) return false;
    return this.moveRow(index, target.index, direction > 0);
  }

  /** 原子保存完整列表, 成功后以新的 index 升序显示第一页. */
  async saveOrder(): Promise<void> {
    if (!this.canSaveOrder) {
      this.error = "仅完整加载且未筛选的非空列表可以保存默认顺序.";
      this.notify();
      return;
    }
    this.saving = true;
    this.loading = true;
    this.error = null;
    this.message = null;
    this.notify();
    try {
      await this.client.saveOrder(this.rows);
      this.manualOrder = false;
      this.query = { ...this.query, sort: "index", direction: "asc", page: 0 };
      const refreshed = await this.load(false);
      this.message = refreshed ? "已保存为默认顺序, index 已从 1 重新编号."
        : "默认顺序已保存, 但列表刷新失败, 请重试刷新.";
    } catch (error) {
      this.error = `顺序保存失败或结果未确认: ${error instanceof Error ? error.message : String(error)}. 可重试, 或点击刷新重新加载列表.`;
    } finally {
      this.saving = false;
      this.loading = false;
      this.notify();
    }
  }

  /** 开始编辑已有元数据的样式, 重复 Bangumi ID 共用同一份旧值快照. */
  editStyle(row: ViewIdsRow, field: IdsStyleDraft["field"]): boolean {
    if (!this.current || this.loading || this.writing || row.bgm_ani_update_at === null) {
      this.error = row.bgm_ani_update_at === null
        ? "动画元数据不存在, 请先同步 Bangumi 信息."
        : "请等待当前请求完成后再编辑.";
      this.notify();
      return false;
    }
    const draft = this.styleDrafts.get(row.bgm_ani_id);
    if (draft && draft.field !== field && draft.dirty) {
      this.error = "该动画还有未保存的字段修改, 请先保存或取消当前编辑.";
      this.notify();
      return false;
    }
    if (!draft || draft.field !== field) {
      this.styleDrafts.set(row.bgm_ani_id, {
        original: { bgm_ani_id: row.bgm_ani_id, color: row.color, class: row.class },
        field,
        color: colorHex(row.color), class: row.class ?? "", dirty: false, saving: false, error: null,
      });
    }
    this.error = null;
    this.notify();
    return true;
  }

  /** 按当前完整排列显示下一条可编辑记录, 跨页时保留排列与选择, 末尾不循环. */
  showNextStyleRow(index: number): ViewIdsRow | null {
    if (!this.canSelect) {
      this.error = "请等待列表加载或保存完成后再切换编辑.";
      this.notify();
      return null;
    }
    const position = this.rows.findIndex((row) => row.index === index);
    if (position < 0) {
      this.error = "当前编辑的记录已不在列表中, 请刷新核对.";
      this.notify();
      return null;
    }
    const next = this.rows.findIndex((row, offset) => offset > position && row.bgm_ani_update_at !== null);
    if (next < 0) return null;
    const page = Math.floor(next / this.query.pageSize);
    if (page !== this.query.page) this.setQuery({ page });
    return this.rows[next];
  }

  /** 更新共享字段输入而不重绘, 避免中断光标或原生颜色选择器. */
  changeStyle(id: number, field: "color" | "class", value: string): void {
    const draft = this.styleDrafts.get(id);
    if (!draft || this.loading || this.writing) {
      this.error = "当前无法编辑动画样式, 请等待请求完成后重试.";
      this.notify();
      return;
    }
    draft[field] = value;
    draft.dirty = draft.color.trim().toLowerCase() !== colorHex(draft.original.color)
      || draft.class.trim() !== (draft.original.class ?? "");
    draft.error = null;
  }

  /** 关闭指定动画的字段编辑, 不改变列表排列或其他动画的草稿. */
  cancelStyle(id: number): void {
    if (this.writing) {
      this.error = "正在保存, 请等待请求完成.";
      this.notify();
      return;
    }
    this.styleDrafts.delete(id);
    this.notify();
  }

  /** 保存并同步所有重复行, 应用颜色时保留编辑器并更新并发校验快照. */
  async saveStyle(id: number, keepEditing = false): Promise<boolean> {
    const draft = this.styleDrafts.get(id);
    if (!draft || !this.current || this.loading || this.writing) {
      this.error = "当前无法保存动画样式, 请等待请求完成或重新打开编辑.";
      this.notify();
      return false;
    }
    let color: number | null;
    try {
      color = parseColor(draft.color);
    } catch (error) {
      draft.error = error instanceof Error ? error.message : String(error);
      this.notify();
      return false;
    }
    if (!draft.dirty) {
      if (keepEditing) {
        draft.color = colorHex(draft.original.color);
        draft.class = draft.original.class ?? "";
        draft.error = null;
      } else this.styleDrafts.delete(id);
      this.notify();
      return true;
    }
    draft.saving = true;
    draft.error = null;
    this.loading = true;
    this.message = null;
    this.notify();
    try {
      const style = await this.client.saveStyle(draft.original, color, draft.class.trim() || null);
      for (const row of this.rows) {
        if (row.bgm_ani_id !== id) continue;
        if ((this.query.sort === "color" && row.color !== style.color)
          || (this.query.sort === "class" && row.class !== style.class)) this.manualOrder = true;
        row.color = style.color;
        row.class = style.class;
      }
      if (keepEditing) {
        draft.original = style;
        draft.color = colorHex(style.color);
        draft.class = style.class ?? "";
        draft.dirty = false;
      } else this.styleDrafts.delete(id);
      this.showPage();
      this.error = null;
      this.message = `动画 ${id} 的颜色和分类已保存.`;
      return true;
    } catch (error) {
      draft.error = `样式保存失败或结果未确认: ${error instanceof Error ? error.message : String(error)}. 输入已保留, 可刷新核对.`;
      return false;
    } finally {
      draft.saving = false;
      this.loading = false;
      this.notify();
    }
  }

  /** 查询和顺序保存客户端. */
  private readonly client = new IdsClient();
  /** 当前完整列表及其显示顺序, 排序和拖动共用此状态. */
  private rows: ViewIdsRow[] = [];
  /** 最近一次非范围选择的原始 index, 排序和分页后仍按记录定位范围起点. */
  private selectionAnchor: number | null = null;
  /** 当前数据是否完整且对应当前查询条件. */
  private current = false;
  /** 当前读取请求取消控制器. */
  private controller: AbortController | null = null;
  /** 当前读取请求序号, 防止旧响应覆盖新条件. */
  private request = 0;

  /** 读取完整快照, 丢弃过期响应并明确报告不完整结果. */
  private async load(resetStyles = true): Promise<boolean> {
    this.controller?.abort();
    const controller = new AbortController();
    this.controller = controller;
    const request = ++this.request;
    this.loading = true;
    this.current = false;
    this.notify();
    try {
      const page = await this.client.listAll({ ...this.query }, controller.signal);
      if (request !== this.request) return false;
      this.rows = sortRows(page.items, this.query);
      if (resetStyles) this.styleDrafts.clear();
      // 新快照可能重新编号 index, 不将旧选择错误套到其他动画上.
      this.clearSelection();
      this.showPage();
      this.manualOrder = false;
      this.current = true;
      this.error = null;
      this.initialized = true;
      this.updatedAt = new Date();
      return true;
    } catch (error) {
      if (controller.signal.aborted || request !== this.request) return false;
      this.error = error instanceof Error ? error.message : String(error);
      return false;
    } finally {
      if (request === this.request) {
        this.loading = false;
        this.notify();
      }
    }
  }

  /** 只确认真正的字段编辑, 普通拖动或表头排序不触发草稿限制. */
  private confirmStyleReload(): boolean {
    if (!this.hasStyleChanges || window.confirm("颜色或分类有未保存的编辑. 重新读取将放弃这些字段修改, 是否继续?")) return true;
    this.notify();
    return false;
  }

  /** 从当前完整列表截取一页, 并修正超出结果范围的页码. */
  private showPage(): void {
    this.query.page = Math.min(this.query.page, Math.max(0, Math.ceil(this.rows.length / this.query.pageSize) - 1));
    const start = this.query.page * this.query.pageSize;
    this.page = { items: this.rows.slice(start, start + this.query.pageSize), total: this.rows.length };
  }

  /** 通知页面重新显示当前状态. */
  private notify(): void {
    this.dispatchEvent(new Event("change"));
  }
}

/** 按字段排序完整列表, bigint 保持整数精度, 空值始终置后且同值按 index 升序. */
function sortRows(rows: readonly ViewIdsRow[], query: IdsQuery): ViewIdsRow[] {
  return [...rows].sort((left, right) => {
    const a = left[query.sort];
    const b = right[query.sort];
    if (a === null) return b === null ? left.index - right.index : 1;
    if (b === null) return -1;
    let compared: number;
    if (IDS_BIGINT_FIELDS.has(query.sort)) {
      const first = BigInt(a);
      const second = BigInt(b);
      compared = first < second ? -1 : first > second ? 1 : 0;
    } else if (typeof a === "number" && typeof b === "number") {
      compared = a - b;
    } else if (query.sort.endsWith("_update_at")) {
      const first = Date.parse(String(a));
      const second = Date.parse(String(b));
      if (!Number.isFinite(first) || !Number.isFinite(second)) {
        throw new Error(`${query.sort} 包含无效时间.`);
      }
      compared = first - second;
    } else {
      compared = String(a).localeCompare(String(b));
    }
    return (query.direction === "asc" ? compared : -compared) || left.index - right.index;
  });
}
