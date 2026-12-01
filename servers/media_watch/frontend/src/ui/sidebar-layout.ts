
// servers/media_watch/frontend/src/ui/sidebar-layout.ts
// 通过可拖动分隔条调整各区域尺寸, 并持久化浏览器布局偏好.

import { element } from "./controls.ts";

/** 管理主列, 弹幕和缓存分隔条, 保留区域最小尺寸并恢复已保存布局. */
export class SidebarLayout {
  /** 恢复兼容旧版的布局设置并绑定拖动, 键盘和窗口尺寸变化. */
  constructor(fail: (error: unknown) => void) {
    this.fail = fail;
    try {
      const saved = localStorage.getItem(STORAGE_KEY);
      if (saved) {
        const value: unknown = JSON.parse(saved);
        if (typeof value === "object" && value !== null) {
          const stored: Record<string, unknown> = { ...value };
          if ("hidden" in value && typeof value.hidden === "boolean") this.hidden = value.hidden;
          for (const [region, key] of [["columns", "player"], ["comments", "comments"], ["caches", "size"]] as const) {
            const size = stored[key];
            if (typeof size === "number" && Number.isFinite(size)) {
              this.sizes[region] = Math.min(95, Math.max(5, size));
            }
          }
        }
      }
    } catch (error) { this.fail(error); }
    this.toggle.onclick = () => {
      this.finish();
      this.hidden = !this.hidden;
      this.render();
      this.save();
    };
    for (const region of ["columns", "comments", "caches"] as const) this.bind(region);
    const observer = new ResizeObserver(() => this.render());
    for (const target of [this.main, this.sidebar, this.player, ...this.fixedPlayerParts,
      element(".danmaku-heading"), element("#danmaku-status"), element("#danmaku-error")]) {
      observer.observe(target);
    }
    window.addEventListener("resize", () => {
      this.finish();
      this.render();
    });
    window.addEventListener("blur", () => this.finish());
    window.addEventListener("pagehide", () => this.finish());
    this.render();
  }

  /** 显示浏览器存储错误的回调. */
  private fail: (error: unknown) => void;
  /** 包含播放器与右栏的主网格. */
  private main = element<HTMLElement>("main");
  /** 包含视频与弹幕的播放器容器. */
  private player = element<HTMLElement>(".player-panel");
  /** 侧边栏网格容器. */
  private sidebar = element<HTMLElement>(".library-sidebar");
  /** 缓存控制区域. */
  private panel = element<HTMLElement>("#cache-panel");
  /** 控制缓存区域显隐的按钮. */
  private toggle = element<HTMLButtonElement>("#cache-toggle");
  /** 需要从播放器总高度扣除的固定工具栏和状态区. */
  private fixedPlayerParts = [element(".player-panel > .section-heading"),
    element(".player-controls"), element(".playback-feedback"), element("#meta")];
  /** 各区域分隔条, 不随文件和缓存列表刷新而重建. */
  private handles: Record<LayoutRegion, HTMLElement> = {
    columns: element("#columns-resizer"),
    comments: element("#comments-resizer"),
    caches: element("#caches-resizer"),
  };
  /** 用户期望的播放器列宽, 弹幕高度和缓存高度百分比. */
  private sizes: Record<LayoutRegion, number> = { columns: 66, comments: 32, caches: 30 };
  /** 当前唯一拖动操作, 保存起点避免分隔条跳动. */
  private drag: ResizeDrag | null = null;
  /** 用户是否隐藏缓存区域. */
  private hidden = false;

  /** 绑定分隔条的指针捕获和方向键, 不干扰播放器键盘快捷键. */
  private bind(region: LayoutRegion): void {
    const handle = this.handles[region];
    handle.onpointerdown = (event) => {
      if (event.button !== 0 || !event.isPrimary || this.drag) return;
      event.preventDefault();
      handle.focus({ preventScroll: true });
      const extent = this.extent(region);
      const [min, max] = this.bounds(region, extent);
      this.drag = {
        region, pointerId: event.pointerId, extent,
        start: region === "columns" ? event.clientX : event.clientY,
        value: Math.min(max, Math.max(min, this.sizes[region])),
      };
      handle.setPointerCapture(event.pointerId);
      handle.classList.add("dragging");
      document.body.classList.add("layout-dragging");
      document.body.dataset.resizeAxis = region === "columns" ? "columns" : "rows";
    };
    handle.onpointermove = (event) => {
      const drag = this.drag;
      if (!drag || drag.region !== region || event.pointerId !== drag.pointerId) return;
      const position = region === "columns" ? event.clientX : event.clientY;
      const direction = region === "columns" ? 1 : -1;
      this.resize(region, drag.value + direction * (position - drag.start) * 100 / drag.extent);
    };
    handle.onpointerup = (event) => this.finish(event.pointerId);
    handle.onpointercancel = (event) => this.finish(event.pointerId);
    handle.onlostpointercapture = (event) => this.finish(event.pointerId);
    handle.onkeydown = (event) => {
      event.stopPropagation();
      if (event.ctrlKey || event.metaKey || event.altKey) return;
      const [min, max] = this.bounds(region, this.extent(region));
      const current = Math.min(max, Math.max(min, this.sizes[region]));
      const forward = region === "columns" ? "ArrowRight" : "ArrowDown";
      const backward = region === "columns" ? "ArrowLeft" : "ArrowUp";
      const direction = region === "columns" ? 1 : -1;
      let next: number;
      if (event.key === "Home") next = min;
      else if (event.key === "End") next = max;
      else if (event.key === forward || event.key === backward) {
        next = current + (event.key === forward ? 1 : -1) * direction * (event.shiftKey ? 10 : 2);
      } else return;
      event.preventDefault();
      this.resize(region, next);
      this.save();
    };
  }

  /** 按当前容器边界更新尺寸, 保存原始偏好以适应后续窗口变化. */
  private resize(region: LayoutRegion, value: number): void {
    const [min, max] = this.bounds(region, this.extent(region));
    this.sizes[region] = Math.min(max, Math.max(min, value));
    this.render();
  }

  /** 结束或取消拖动, 释放指针并只在结束时写入浏览器存储. */
  private finish(pointerId?: number): void {
    const drag = this.drag;
    if (!drag || pointerId !== undefined && pointerId !== drag.pointerId) return;
    this.drag = null;
    const handle = this.handles[drag.region];
    if (handle.hasPointerCapture(drag.pointerId)) handle.releasePointerCapture(drag.pointerId);
    handle.classList.remove("dragging");
    document.body.classList.remove("layout-dragging");
    delete document.body.dataset.resizeAxis;
    this.save();
  }

  /** 计算可分配的净宽度或净高度, 移动端弹幕采用固定像素基准避免自适应反馈循环. */
  private extent(region: LayoutRegion): number {
    if (region === "columns") {
      const style = getComputedStyle(this.main);
      return Math.max(1, this.main.clientWidth - parseFloat(style.paddingLeft)
        - parseFloat(style.paddingRight) - this.handles.columns.offsetWidth);
    }
    if (region === "caches") return Math.max(1, this.sidebar.clientHeight - this.handles.caches.offsetHeight);
    if (window.matchMedia("(max-width: 900px)").matches) return 600;
    return Math.max(1, this.player.clientHeight - this.handles.comments.offsetHeight
      - this.fixedPlayerParts.reduce((height, part) => height + part.offsetHeight, 0));
  }

  /** 为视频, 列表和操作按钮保留空间, 防止拖动将区域完全压扁. */
  private bounds(region: LayoutRegion, extent: number): [number, number] {
    let min: number;
    let max: number;
    if (region === "columns") {
      min = 360;
      max = extent - 320;
    } else if (region === "caches") {
      min = 120;
      max = extent - 220;
    } else {
      min = Math.max(110, element(".danmaku-heading").offsetHeight
        + element("#danmaku-status").offsetHeight + element("#danmaku-error").offsetHeight + 36);
      max = window.matchMedia("(max-width: 900px)").matches
        ? Math.min(360, window.innerHeight * 0.45) : extent - 140;
    }
    min = Math.min(min, Math.max(0, max));
    return [min * 100 / extent, Math.max(min, max) * 100 / extent];
  }

  /** 将受当前窗口约束的尺寸应用到布局和分隔条无障碍状态. */
  private render(): void {
    this.panel.hidden = this.hidden;
    this.sidebar.classList.toggle("cache-hidden", this.hidden);
    this.handles.caches.hidden = this.hidden;
    for (const region of ["columns", "comments", "caches"] as const) {
      if (region === "columns" && window.matchMedia("(max-width: 900px)").matches) continue;
      const extent = this.extent(region);
      const [min, max] = this.bounds(region, extent);
      const value = Math.min(max, Math.max(min, this.sizes[region]));
      if (region === "columns") {
        this.main.style.setProperty("--player-share", `${value}fr`);
        this.main.style.setProperty("--sidebar-share", `${100 - value}fr`);
      } else if (region === "caches") {
        this.sidebar.style.setProperty("--files-share", `${100 - value}fr`);
        this.sidebar.style.setProperty("--cache-share", `${value}fr`);
      } else this.player.style.setProperty("--comments-height", `${value * extent / 100}px`);
      const handle = this.handles[region];
      handle.setAttribute("aria-valuemin", String(Math.round(min)));
      handle.setAttribute("aria-valuemax", String(Math.round(max)));
      handle.setAttribute("aria-valuenow", String(Math.round(value)));
      handle.setAttribute("aria-valuetext", `${Math.round(value)}%`);
    }
    this.toggle.textContent = this.hidden ? "Show caches" : "Hide caches";
    this.toggle.setAttribute("aria-expanded", String(!this.hidden));
  }

  /** 持久化用户布局偏好并显式报告存储失败. */
  private save(): void {
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify({
        hidden: this.hidden, size: this.sizes.caches, player: this.sizes.columns, comments: this.sizes.comments,
      }));
    }
    catch (error) { this.fail(error); }
  }
}

/** 标识三种互不影响的可调整区域. */
type LayoutRegion = "columns" | "comments" | "caches";

/** 保存单次指针拖动的基准, 不在每次移动时累积舍入误差. */
interface ResizeDrag {
  /** 当前拖动的区域. */
  region: LayoutRegion;
  /** 持有指针捕获的输入标识. */
  pointerId: number;
  /** 拖动开始时沿主轴的位置. */
  start: number;
  /** 拖动开始时已应用的百分比. */
  value: number;
  /** 本次拖动使用的像素分配基准. */
  extent: number;
}

/** 浏览器中保存侧边栏布局的键. */
const STORAGE_KEY = "anime-server-sidebar-layout";
