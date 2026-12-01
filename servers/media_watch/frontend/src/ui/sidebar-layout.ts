
// servers/media_watch/frontend/src/ui/sidebar-layout.ts
// 管理缓存区域的显示和尺寸并保存浏览器布局偏好.

import { element } from "./controls.ts";

/** 保存和恢复缓存区域的可见性与高度比例. */
export class SidebarLayout {
  /** 读取布局偏好并绑定缓存区域控件. */
  constructor(fail: (error: unknown) => void) {
    this.fail = fail;
    try {
      const saved = localStorage.getItem(STORAGE_KEY);
      if (saved) {
        const value: unknown = JSON.parse(saved);
        if (typeof value === "object" && value !== null) {
          if ("hidden" in value && typeof value.hidden === "boolean") this.hidden = value.hidden;
          if ("size" in value && typeof value.size === "number" && Number.isFinite(value.size)) {
            this.size = Math.min(50, Math.max(20, value.size));
          }
        }
      }
    } catch (error) { this.fail(error); }
    this.render();
    this.toggle.onclick = () => {
      this.hidden = !this.hidden;
      this.render();
      this.save();
    };
    this.slider.oninput = () => {
      this.size = Number(this.slider.value);
      this.render();
      this.save();
    };
  }

  /** 显示浏览器存储错误的回调. */
  private fail: (error: unknown) => void;
  /** 侧边栏网格容器. */
  private sidebar = element<HTMLElement>(".library-sidebar");
  /** 缓存控制区域. */
  private panel = element<HTMLElement>("#cache-panel");
  /** 控制缓存区域显隐的按钮. */
  private toggle = element<HTMLButtonElement>("#cache-toggle");
  /** 控制缓存区域所占比例的滑块. */
  private slider = element<HTMLInputElement>("#cache-size");
  /** 用户是否隐藏缓存区域. */
  private hidden = false;
  /** 缓存区域的目标高度百分比. */
  private size = 30;

  /** 将偏好应用到布局和无障碍状态. */
  private render(): void {
    this.panel.hidden = this.hidden;
    this.sidebar.classList.toggle("cache-hidden", this.hidden);
    this.sidebar.style.setProperty("--cache-share", `${this.size}%`);
    this.sidebar.style.setProperty("--cache-mobile-height", `${this.size * 8}px`);
    this.slider.value = String(this.size);
    this.toggle.textContent = this.hidden ? "Show caches" : "Hide caches";
    this.toggle.setAttribute("aria-expanded", String(!this.hidden));
  }

  /** 持久化用户布局偏好并显式报告存储失败. */
  private save(): void {
    try { localStorage.setItem(STORAGE_KEY, JSON.stringify({ hidden: this.hidden, size: this.size })); }
    catch (error) { this.fail(error); }
  }
}

/** 浏览器中保存侧边栏布局的键. */
const STORAGE_KEY = "anime-server-sidebar-layout";
