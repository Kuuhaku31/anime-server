
// servers/media_watch/frontend/src/ui/media-index.ts
// 管理全部媒体目录的后台索引任务及紧凑进度条.

import {
  ApiError, cancelMediaIndexTask, getMediaIndexTask, startMediaIndexTask,
} from "../api/anime-server.ts";
import type { MediaIndexTask } from "../state/player-state.ts";
import { element } from "./controls.ts";

/** 管理媒体索引任务并在终态刷新媒体列表. */
export class MediaIndexPanel {
  /** 绑定扫描, 取消和媒体刷新回调. */
  constructor(refresh: () => Promise<void>, fail: (error: unknown) => void) {
    this.refresh = refresh;
    this.fail = fail;
    this.startButton.onclick = () => { void this.start(); };
    this.cancelButton.onclick = () => { void this.cancel(); };
  }

  /** 保存全部授权目录并恢复服务端保留的任务状态. */
  async initialize(folderIds: string[]): Promise<void> {
    const task = await getMediaIndexTask();
    this.folderIds = [...folderIds];
    this.task = task ?? null;
    this.renderTask();
    if (!task) return;
    if (this.active) this.schedulePoll();
    else await this.finish();
  }

  /** 媒体索引完成时刷新的回调. */
  private refresh: () => Promise<void>;
  /** 显示请求错误和索引失败的回调. */
  private fail: (error: unknown) => void;
  /** 每次索引时提交的全部授权文件夹标识. */
  private folderIds: string[] = [];
  /** 启动索引任务按钮. */
  private startButton = element<HTMLButtonElement>("#media-index-start");
  /** 取消索引任务按钮. */
  private cancelButton = element<HTMLButtonElement>("#media-index-cancel");
  /** 紧凑的阶段进度条. */
  private progress = element<HTMLProgressElement>("#media-index-progress");
  /** 当前任务快照. */
  private task: MediaIndexTask | null = null;
  /** 当前轮询定时器. */
  private timer: number | null = null;
  /** 防止终态重复触发媒体列表刷新. */
  private refreshedTaskId: string | null = null;

  /** 提交全部授权目录并在冲突时恢复已有任务. */
  private async start(): Promise<void> {
    if (this.folderIds.length === 0) return;
    this.startButton.disabled = true;
    try {
      this.task = await startMediaIndexTask(this.folderIds);
      this.refreshedTaskId = null;
      this.renderTask();
      this.schedulePoll();
    } catch (error) {
      if (error instanceof ApiError && error.status === 409) {
        try {
          const task = await getMediaIndexTask();
          if (!task) throw new Error("The conflicting media index task is no longer available.");
          this.task = task;
          this.renderTask();
          this.schedulePoll();
        } catch (lookupError) { this.fail(lookupError); }
      } else {
        this.fail(error);
      }
    } finally {
      this.startButton.disabled = this.active || this.folderIds.length === 0;
    }
  }

  /** 发出取消请求并继续轮询直到 worker 确认退出. */
  private async cancel(): Promise<void> {
    if (!this.task) return;
    this.cancelButton.disabled = true;
    try {
      this.task = await cancelMediaIndexTask(this.task.task_id);
      this.renderTask();
      this.schedulePoll();
    } catch (error) {
      this.fail(error);
      this.renderTask();
    }
  }

  /** 只在任务活动期间安排单个下一轮请求. */
  private schedulePoll(): void {
    if (this.timer !== null) window.clearTimeout(this.timer);
    this.timer = null;
    if (!this.active) {
      void this.finish();
      return;
    }
    this.timer = window.setTimeout(() => { void this.poll(); }, 1000);
  }

  /** 读取最新任务快照并安排后续轮询或终态刷新. */
  private async poll(): Promise<void> {
    this.timer = null;
    const taskId = this.task?.task_id;
    try {
      const task = await getMediaIndexTask();
      const current = this.task;
      if (!current || current.task_id !== taskId) return;
      if (!task) {
        this.task = null;
        this.renderTask();
        this.fail(new Error("Media index task is no longer available. The service may have restarted."));
        try { await this.refresh(); }
        catch (error) { this.fail(error); }
        return;
      }
      if (current.status !== "cancelling" || task.status !== "running") this.task = task;
      this.renderTask();
    } catch (error) {
      this.fail(error);
    }
    this.schedulePoll();
  }

  /** 终止轮询, 报告失败并刷新一次媒体列表. */
  private async finish(): Promise<void> {
    if (!this.task || this.refreshedTaskId === this.task.task_id) return;
    this.refreshedTaskId = this.task.task_id;
    if (this.task.status === "failed" || this.task.status === "completed_with_errors") {
      const details = this.task.failures.map((failure) => {
        const path = [failure.folder_id, failure.related_path].filter(Boolean).join("/");
        return `${path ? `${path}: ` : ""}${failure.message}`;
      }).join("\n");
      this.fail(new Error(`Media indexing ${this.task.status}. ${this.task.hashes_failed} file(s) failed.${details ? `\n${details}` : ""}`));
    }
    try { await this.refresh(); }
    catch (error) { this.fail(error); }
  }

  /** 仅用进度条显示活动索引阶段, 未知总数时显示不确定进度. */
  private renderTask(): void {
    const task = this.task;
    const active = this.active;
    this.startButton.disabled = active || this.folderIds.length === 0;
    this.cancelButton.hidden = !active;
    this.cancelButton.disabled = task?.status === "cancelling";
    this.progress.hidden = !active;
    if (!task || !active) return;
    const label = task.status === "cancelling" ? "Cancelling media indexing" : `Media indexing: ${task.phase}`;
    this.progress.setAttribute("aria-label", label);
    this.progress.title = label;
    if (task.phase === "scanning" || task.total === 0) {
      this.progress.removeAttribute("value");
    } else {
      this.progress.max = task.total;
      this.progress.value = Math.min(task.completed, task.total);
    }
  }

  /** 判断当前任务是否仍在运行或等待取消. */
  private get active(): boolean {
    return this.task?.status === "running" || this.task?.status === "cancelling";
  }
}
