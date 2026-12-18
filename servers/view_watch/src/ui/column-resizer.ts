
// servers/view_watch/src/ui/column-resizer.ts
// 为剧集和动画 ID 表格共享拖动, 键盘调整及恢复默认列宽行为.

import { element } from "../utils/dom.ts";

/** 创建列宽调整手柄, 由调用方同步表格尺寸并保存设置. */
export function columnResizer(
  name: string, widths: number[], index: number, defaultWidth: number,
  update: () => void, save: () => void,
): HTMLElement {
  const handle = element("span", undefined, "column-resizer");
  handle.tabIndex = 0;
  handle.setAttribute("role", "separator");
  handle.setAttribute("aria-orientation", "vertical");
  handle.setAttribute("aria-label", `调整${name}列宽`);
  handle.setAttribute("aria-valuemin", "50");
  handle.setAttribute("aria-valuemax", "4000");
  handle.title = "拖动调整列宽, 双击恢复默认";
  /** 当前指针拖动的起始状态. */
  let drag: {
    /** 正在拖动的指针标识. */ pointerId: number;
    /** 拖动起始水平坐标. */ x: number;
    /** 拖动起始列宽. */ width: number;
  } | null = null;
  handle.addEventListener("pointerdown", (event) => {
    if (event.button !== 0) return;
    event.preventDefault();
    drag = { pointerId: event.pointerId, x: event.clientX, width: widths[index] };
    handle.setPointerCapture(event.pointerId);
  });
  handle.addEventListener("pointermove", (event) => {
    if (!drag || drag.pointerId !== event.pointerId) return;
    widths[index] = Math.max(50, Math.min(4000, Math.round(drag.width + event.clientX - drag.x)));
    update();
  });
  handle.addEventListener("pointerup", (event) => {
    if (!drag || drag.pointerId !== event.pointerId) return;
    drag = null;
    save();
  });
  handle.addEventListener("pointercancel", (event) => {
    if (!drag || drag.pointerId !== event.pointerId) return;
    widths[index] = drag.width;
    drag = null;
    update();
  });
  handle.addEventListener("dblclick", () => {
    widths[index] = defaultWidth;
    update();
    save();
  });
  handle.addEventListener("keydown", (event) => {
    if (!["ArrowLeft", "ArrowRight", "Home"].includes(event.key)) return;
    event.preventDefault();
    const step = event.shiftKey ? 50 : 10;
    widths[index] = event.key === "Home" ? defaultWidth
      : Math.max(50, Math.min(4000, widths[index] + (event.key === "ArrowRight" ? step : -step)));
    update();
    save();
  });
  return handle;
}
