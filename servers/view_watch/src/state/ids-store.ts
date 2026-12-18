
// servers/view_watch/src/state/ids-store.ts
// 管理只读动画 ID 列表, 取消过期请求并修正越界分页.

import { IdsClient } from "../api/ids-client.ts";
import type { IdsPage, IdsQuery } from "../models/ids.ts";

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
  /** 只读 PostgREST 客户端. */
  private readonly client = new IdsClient();
  /** 当前请求取消控制器. */
  private controller: AbortController | null = null;
  /** 当前请求序号, 防止旧响应覆盖新条件. */
  private request = 0;

  /** 按更新后的条件查询列表. */
  setQuery(change: Partial<IdsQuery>): void {
    this.query = { ...this.query, ...change };
    void this.refresh();
  }

  /** 加载当前页, 保留上次结果并明确显示请求错误. */
  async refresh(): Promise<boolean> {
    this.controller?.abort();
    const controller = new AbortController();
    this.controller = controller;
    const request = ++this.request;
    this.loading = true;
    this.notify();
    try {
      const page = await this.client.list({ ...this.query }, controller.signal);
      if (request !== this.request) return false;
      if (this.query.page > 0 && this.query.page * this.query.pageSize >= page.total) {
        this.query.page = Math.max(0, Math.ceil(page.total / this.query.pageSize) - 1);
        return this.refresh();
      }
      this.page = page;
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

  /** 通知页面重新显示当前状态. */
  private notify(): void {
    this.dispatchEvent(new Event("change"));
  }
}
