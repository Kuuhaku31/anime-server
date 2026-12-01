
// servers/media_watch/frontend/src/ui/media-index.ts
// 提供目录选择, 后台媒体索引进度, 取消和结果展示.

import {
  cancelMediaIndexTask, getMediaIndexTask, startMediaIndexTask,
} from "../api/anime-server.ts";
import { ApiError } from "../api/anime-server.ts";
import type { MediaIndexTask } from "../state/player-state.ts";
import { element } from "./controls.ts";

/** 管理媒体索引任务并在终态刷新媒体列表. */
export class MediaIndexPanel {
  /** 绑定目录选择, 提交, 取消和媒体刷新回调. */
  constructor(refresh: () => Promise<void>, fail: (error: unknown) => void) {
    this.refresh = refresh;
    this.fail = fail;
    this.selectAll.onchange = () => {
      this.selectAll.indeterminate = false;
      for (const checkbox of this.folderList.querySelectorAll<HTMLInputElement>("input[data-folder-id]")) {
        checkbox.checked = this.selectAll.checked;
      }
    };
    this.clearButton.onclick = () => {
      for (const checkbox of this.folderList.querySelectorAll<HTMLInputElement>("input[data-folder-id]")) {
        checkbox.checked = false;
      }
      this.selectAll.checked = false;
      this.selectAll.indeterminate = false;
    };
    this.folderList.addEventListener("change", () => {
      const checkboxes = [...this.folderList.querySelectorAll<HTMLInputElement>("input[data-folder-id]")];
      const selected = checkboxes.filter((checkbox) => checkbox.checked).length;
      this.selectAll.checked = checkboxes.length > 0 && selected === checkboxes.length;
      this.selectAll.indeterminate = selected > 0 && selected < checkboxes.length;
    });
    this.startButton.onclick = () => { void this.start(); };
    this.cancelButton.onclick = () => { void this.cancel(); };
  }

  /** 初始化授权目录并恢复服务端保留的任务状态. */
  async initialize(folderIds: string[]): Promise<void> {
    this.renderFolders(folderIds);
    const task = await getMediaIndexTask();
    if (!task) return;
    this.task = task;
    if (this.active) {
      const checkboxes = [...this.folderList.querySelectorAll<HTMLInputElement>("input[data-folder-id]")];
      for (const checkbox of checkboxes) {
        checkbox.checked = task.folder_ids.includes(checkbox.dataset.folderId ?? "");
      }
      const selectedCount = checkboxes.filter((checkbox) => checkbox.checked).length;
      this.selectAll.checked = checkboxes.length > 0 && selectedCount === checkboxes.length;
      this.selectAll.indeterminate = selectedCount > 0 && selectedCount < checkboxes.length;
    }
    this.renderTask();
    if (this.active) this.schedulePoll();
    else await this.refresh();
  }

  /** 负责媒体列表成功刷新后的调用. */
  private refresh: () => Promise<void>;
  /** 负责显示未处理 API 或刷新错误的回调. */
  private fail: (error: unknown) => void;
  /** 文件夹选择容器. */
  private folderList = element<HTMLDivElement>("#media-index-folders");
  /** 全选控制项. */
  private selectAll = element<HTMLInputElement>("#media-index-all");
  /** 启动索引任务按钮. */
  private startButton = element<HTMLButtonElement>("#media-index-start");
  /** 清空所有选择的按钮. */
  private clearButton = element<HTMLButtonElement>("#media-index-clear");
  /** 取消索引任务按钮. */
  private cancelButton = element<HTMLButtonElement>("#media-index-cancel");
  /** 任务状态说明. */
  private status = element<HTMLParagraphElement>("#media-index-status");
  /** 任务扫描, 路径和哈希累计统计. */
  private details = element<HTMLParagraphElement>("#media-index-details");
  /** 阶段进度条. */
  private progress = element<HTMLProgressElement>("#media-index-progress");
  /** 当前任务失败详情列表. */
  private failures = element<HTMLOListElement>("#media-index-failures");
  /** 当前任务快照. */
  private task: MediaIndexTask | null = null;
  /** 当前轮询定时器. */
  private timer: number | null = null;
  /** 防止终态重复触发媒体列表刷新. */
  private refreshedTaskId: string | null = null;

  /** 按授权 folder ID 创建可安全展示的选择项. */
  private renderFolders(folderIds: string[]): void {
    this.folderList.replaceChildren();
    for (const folderId of folderIds) {
      const label = document.createElement("label");
      label.className = "media-index-folder";
      const checkbox = document.createElement("input");
      checkbox.type = "checkbox";
      checkbox.checked = true;
      checkbox.dataset.folderId = folderId;
      const name = document.createElement("span");
      name.textContent = folderId;
      label.append(checkbox, name);
      this.folderList.append(label);
    }
    this.selectAll.checked = folderIds.length > 0;
    this.selectAll.indeterminate = false;
    this.selectAll.disabled = folderIds.length === 0;
    this.startButton.disabled = folderIds.length === 0;
  }

  /** 提交选中的目录并接收冲突时的当前活动任务. */
  private async start(): Promise<void> {
    const folderIds = [...this.folderList.querySelectorAll<HTMLInputElement>("input[data-folder-id]")]
      .filter((checkbox) => checkbox.checked)
      .map((checkbox) => checkbox.dataset.folderId)
      .filter((folderId): folderId is string => !!folderId);
    if (folderIds.length === 0) {
      this.status.textContent = "Select at least one folder to index.";
      return;
    }
    this.startButton.disabled = true;
    try {
      this.task = await startMediaIndexTask(folderIds);
      this.refreshedTaskId = null;
      this.renderTask();
      this.schedulePoll();
    } catch (error) {
      const active = await getMediaIndexTask().catch(() => undefined);
      if (error instanceof ApiError && error.status === 409 && active) {
        this.task = active;
        this.renderTask();
        this.schedulePoll();
      } else {
        this.fail(error);
      }
    } finally {
      this.startButton.disabled = this.active || folderIds.length === 0;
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
    } finally {
      this.cancelButton.disabled = !this.active;
    }
  }

  /** 只在任务活动期间安排单个下一轮请求. */
  private schedulePoll(): void {
    if (this.timer !== null) window.clearTimeout(this.timer);
    if (!this.active) {
      void this.finish();
      return;
    }
    this.timer = window.setTimeout(() => { void this.poll(); }, 1000);
  }

  /** 读取最新任务快照并安排后续轮询或终态刷新. */
  private async poll(): Promise<void> {
    this.timer = null;
    try {
      const task = await getMediaIndexTask();
      if (task) this.task = task;
      this.renderTask();
    } catch (error) {
      this.fail(error);
    }
    if (this.active) this.schedulePoll();
    else await this.finish();
  }

  /** 终止轮询并刷新一次媒体列表. */
  private async finish(): Promise<void> {
    if (!this.task || this.refreshedTaskId === this.task.task_id) return;
    this.refreshedTaskId = this.task.task_id;
    try { await this.refresh(); }
    catch (error) { this.fail(error); }
  }

  /** 渲染任务状态, 数据量, 进度条和有限失败详情. */
  private renderTask(): void {
    const task = this.task;
    const active = this.active;
    const folders = this.folderList.querySelectorAll<HTMLInputElement>("input[data-folder-id]");
    this.startButton.disabled = active || folders.length === 0;
    this.selectAll.disabled = active || folders.length === 0;
    this.clearButton.disabled = active || folders.length === 0;
    for (const checkbox of folders) checkbox.disabled = active;
    this.cancelButton.hidden = !active;
    this.cancelButton.disabled = task?.status === "cancelling";
    if (!task) {
      this.status.textContent = "Select folders, then scan paths and calculate media hashes.";
      this.details.textContent = "";
      this.progress.hidden = true;
      this.failures.replaceChildren();
      return;
    }
    const current = [task.folder_id, task.related_path].filter(Boolean).join("/");
    const phase = phaseLabel(task.phase);
    const counters = task.phase === "scanning"
      ? `${task.paths_scanned} files discovered`
      : `${task.completed}/${task.total}`;
    this.status.textContent = `${task.status}: ${phase}${current ? ` - ${current}` : ""} (${counters})`;
    this.progress.hidden = !active || task.phase === "scanning";
    this.progress.max = Math.max(task.total, 1);
    this.progress.value = Math.min(task.completed, this.progress.max);
    this.details.textContent =
      `Scanned ${task.paths_scanned}; paths synchronized ${task.paths_synced}; stale paths removed ${task.paths_deleted}; ` +
      `hashes succeeded ${task.hashes_succeeded}; failed ${task.hashes_failed}; ${formatBytes(task.bytes_processed)} read.`;
    this.failures.replaceChildren();
    for (const failure of task.failures) {
      const item = document.createElement("li");
      const media = [failure.folder_id, failure.related_path].filter(Boolean).join("/");
      item.textContent = `${media ? `${media}: ` : ""}${failure.message}`;
      this.failures.append(item);
    }
    if (!active && task.hashes_failed > 0 && task.failures.length === 0) {
      this.status.textContent += `; ${task.hashes_failed} file(s) failed`;
    }
  }

  /** 判断当前任务是否仍在运行或等待取消. */
  private get active(): boolean {
    return this.task?.status === "running" || this.task?.status === "cancelling";
  }
}

/** 将后端阶段名转为界面提示. */
function phaseLabel(phase: string): string {
  const labels: Record<string, string> = {
    scanning: "scanning folders",
    syncing_paths: "synchronizing paths",
    hashing: "calculating hashes",
    writing_hashes: "saving hashes",
    completed: "completed",
    cancelled: "cancelled",
    failed: "failed",
  };
  return labels[phase] ?? phase;
}

/** 将字节计数转为便于读取的单位. */
function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  const units = ["KiB", "MiB", "GiB", "TiB"];
  let value = bytes / 1024;
  let unit = units[0];
  for (let index = 1; value >= 1024 && index < units.length; index += 1) {
    value /= 1024;
    unit = units[index];
  }
  return `${value.toFixed(1)} ${unit}`;
}
