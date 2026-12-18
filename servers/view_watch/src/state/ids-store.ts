
// servers/view_watch/src/state/ids-store.ts
// 管理完整动画 ID 快照, 分页重排草稿和默认顺序保存.

import { IdsClient } from "../api/ids-client.ts";
import type { IdsPage, IdsQuery, ViewIdsRow } from "../models/ids.ts";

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
  /** 是否存在尚未保存的手工重排. */
  orderChanged = false;
  /** 顺序操作的可见反馈. */
  message: string | null = null;

  /** 仅完整且未筛选的最新快照允许修改顺序. */
  get canReorder(): boolean {
    return this.current && !this.loading && !this.saving && !this.query.search.trim();
  }

  /** 非空完整列表可以把当前显示顺序保存为默认值. */
  get canSaveOrder(): boolean {
    return this.canReorder && this.rows.length > 0;
  }

  /** 查询条件变化时重新读取, 翻页仅切换完整草稿的显示范围. */
  setQuery(change: Partial<IdsQuery>): void {
    const query = { ...this.query, ...change };
    const changed = query.search !== this.query.search || query.sort !== this.query.sort
      || query.direction !== this.query.direction;
    if (this.saving || (this.orderChanged && changed)) {
      this.error = "请先保存当前顺序或放弃调整, 再修改筛选和排序.";
      this.notify();
      return;
    }
    if (!Number.isSafeInteger(query.page) || query.page < 0
      || ![20, 50, 100, 200, 500, 1000].includes(query.pageSize)) {
      this.error = "无效分页.";
      this.notify();
      return;
    }
    this.query = query;
    if (!changed && this.current) {
      this.showPage();
      this.notify();
    } else {
      this.message = null;
      void this.load();
    }
  }

  /** 刷新服务器快照, 不静默丢弃待保存的顺序. */
  async refresh(): Promise<boolean> {
    if (this.saving || this.orderChanged) {
      this.error = "请先保存当前顺序或放弃调整后再刷新.";
      this.notify();
      return false;
    }
    this.message = null;
    return this.load();
  }

  /** 把指定记录移到目标记录前后, 相同 Bangumi ID 仍按原 index 区分. */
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
    if (index === target) return false;
    const [row] = this.rows.splice(from, 1);
    const position = this.rows.findIndex((item) => item.index === target) + (after ? 1 : 0);
    this.rows.splice(position, 0, row);
    this.orderChanged = this.rows.some((item, offset) => item.index !== this.originalOrder[offset]);
    this.query.page = Math.floor(position / this.query.pageSize);
    this.error = null;
    this.message = null;
    this.showPage();
    this.notify();
    return true;
  }

  /** 通过键盘逐行移动, 越过分页边界时自动显示目标页. */
  moveBy(index: number, direction: -1 | 1): boolean {
    const position = this.rows.findIndex((row) => row.index === index);
    const target = this.rows[position + direction];
    if (position < 0) {
      this.error = "待移动的记录已不在当前列表中, 请刷新核对.";
      this.notify();
      return false;
    }
    if (!target) return false;
    return this.moveRow(index, target.index, direction > 0);
  }

  /** 放弃本地草稿并重新查询服务器, 不回写数据库. */
  async discardOrder(): Promise<void> {
    if (this.saving) {
      this.error = "正在保存默认顺序, 请等待请求完成.";
      this.notify();
      return;
    }
    this.orderChanged = false;
    this.message = null;
    await this.load();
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
      this.orderChanged = false;
      this.query = { ...this.query, sort: "index", direction: "asc", page: 0 };
      const refreshed = await this.load();
      this.message = refreshed ? "已保存为默认顺序, index 已从 1 重新编号."
        : "默认顺序已保存, 但列表刷新失败, 请重试刷新.";
    } catch (error) {
      this.error = `顺序保存失败或结果未确认: ${error instanceof Error ? error.message : String(error)}. 可重试, 或放弃本地调整并刷新核对.`;
    } finally {
      this.saving = false;
      this.loading = false;
      this.notify();
    }
  }

  /** 查询和顺序保存客户端. */
  private readonly client = new IdsClient();
  /** 完整筛选结果, 手工重排不会丢失其他分页记录. */
  private rows: ViewIdsRow[] = [];
  /** 最近一次成功查询的排列, 用于判断草稿是否恢复原状. */
  private originalOrder: number[] = [];
  /** 当前数据是否完整且对应当前查询条件. */
  private current = false;
  /** 当前读取请求取消控制器. */
  private controller: AbortController | null = null;
  /** 当前读取请求序号, 防止旧响应覆盖新条件. */
  private request = 0;

  /** 读取完整快照, 丢弃过期响应并明确报告不完整结果. */
  private async load(): Promise<boolean> {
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
      this.rows = page.items;
      this.originalOrder = this.rows.map((row) => row.index);
      this.showPage();
      this.orderChanged = false;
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

  /** 从完整草稿截取当前页, 并修正超出结果范围的页码. */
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
