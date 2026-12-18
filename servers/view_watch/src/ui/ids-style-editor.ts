
// servers/view_watch/src/ui/ids-style-editor.ts
// 点击动画颜色和分类字段进入共享行内编辑, 保留输入并显示保存失败原因.

import type { ViewIdsRow } from "../models/ids.ts";
import { IdsStore } from "../state/ids-store.ts";
import { colorHex } from "../utils/color.ts";
import { button, element } from "../utils/dom.ts";

/** 按 color, class 和操作的顺序创建单行单元格, 同动画的重复行共用草稿. */
export function idsStyleCells(row: ViewIdsRow, store: IdsStore): HTMLTableCellElement[] {
  const colorCell = element("td");
  const classCell = element("td");
  const actions = element("td", undefined, "ids-style-actions");
  const draft = store.styleDrafts.get(row.bgm_ani_id);
  if (!draft) {
    colorCell.append(styleValue(row, "color", store));
    classCell.append(styleValue(row, "class", store));
    if (row.bgm_ani_update_at === null) actions.append(element("span", "请先同步元数据", "muted"));
    return [colorCell, classCell, actions];
  }

  const colorControls = element("div", undefined, "ids-color-editor");
  const picker = element("input");
  picker.type = "color";
  picker.value = /^#[0-9a-f]{6}$/i.test(draft.color.trim())
    ? draft.color.trim().toLowerCase() : colorHex(draft.original.color) || "#000000";
  picker.dataset.styleField = "picker";
  picker.setAttribute("aria-label", `动画 ${row.bgm_ani_id} 的颜色选择器`);
  picker.title = "选择 RGB 背景色, 清空右侧文本可设为 NULL";
  const colorInput = element("input");
  colorInput.type = "text";
  colorInput.value = draft.color;
  colorInput.placeholder = "#rrggbb";
  colorInput.dataset.styleField = "color";
  colorInput.setAttribute("aria-label", `动画 ${row.bgm_ani_id} 的颜色值`);
  colorInput.title = "#rrggbb, 留空表示 NULL";
  const classInput = element("input");
  classInput.type = "text";
  classInput.value = draft.class;
  classInput.placeholder = "未分类";
  classInput.dataset.styleField = "class";
  classInput.setAttribute("aria-label", `动画 ${row.bgm_ani_id} 的分类`);
  classInput.className = "ids-class-input";

  /** 输入时同步可见的重复编辑器, 不重建 DOM 或关闭原生颜色选择器. */
  const change = (field: "color" | "class", value: string): void => {
    store.changeStyle(row.bgm_ani_id, field, value);
    for (const input of document.querySelectorAll<HTMLInputElement>(`input[data-style-id="${row.bgm_ani_id}"]`)) {
      if (input.dataset.styleField === "color" && input.value !== draft.color) input.value = draft.color;
      if (input.dataset.styleField === "class" && input.value !== draft.class) input.value = draft.class;
      if (input.dataset.styleField === "picker" && /^#[0-9a-f]{6}$/i.test(draft.color.trim())) {
        input.value = draft.color.trim().toLowerCase();
      }
    }
    if (!draft.error) {
      for (const error of document.querySelectorAll<HTMLElement>(`.ids-style-error[data-style-id="${row.bgm_ani_id}"]`)) {
        error.textContent = "";
        error.hidden = true;
      }
    }
  };
  for (const input of [picker, colorInput, classInput]) {
    input.dataset.styleId = String(row.bgm_ani_id);
    input.disabled = store.loading || store.writing;
    input.autocomplete = "off";
    input.draggable = false;
    input.addEventListener("input", () => change(input === classInput ? "class" : "color", input.value));
    if (input.type === "text") {
      input.addEventListener("keydown", (event) => {
        if (event.isComposing) return;
        if (event.key === "Enter") { event.preventDefault(); void store.saveStyle(row.bgm_ani_id); }
        if (event.key === "Escape") { event.preventDefault(); store.cancelStyle(row.bgm_ani_id); }
      });
    }
  }
  colorControls.append(picker, colorInput);
  colorCell.append(colorControls);
  classCell.append(classInput);
  const save = button(draft.saving ? "保存中" : "保存", () => { void store.saveStyle(row.bgm_ani_id); }, "primary");
  const cancel = button("取消", () => store.cancelStyle(row.bgm_ani_id));
  save.disabled = cancel.disabled = store.loading || store.writing;
  const buttons = element("div", undefined, "ids-style-buttons");
  buttons.append(save, cancel);
  const error = element("span", draft.error ?? "", "error ids-style-error");
  error.dataset.styleId = String(row.bgm_ani_id);
  error.setAttribute("role", "alert");
  error.hidden = !draft.error;
  actions.append(buttons, error);
  return [colorCell, classCell, actions];
}

/** 将字段值作为可键盘操作的编辑入口, 重绘后聚焦所点击记录的对应输入框. */
function styleValue(row: ViewIdsRow, field: "color" | "class", store: IdsStore): HTMLButtonElement {
  const text = field === "color" ? colorHex(row.color) || "-" : row.class ?? "-";
  const label = field === "color" ? "颜色" : "分类";
  const value = button(text, () => {
    const body = value.closest("tbody");
    store.editStyle(row);
    body?.querySelector<HTMLInputElement>(`tr[data-index="${row.index}"] input[data-style-field="${field}"]`)
      ?.focus({ preventScroll: true });
  }, "ids-style-value truncate");
  value.setAttribute("aria-label", `编辑动画 ${row.bgm_ani_id} 的${label}`);
  value.disabled = store.loading || store.writing || row.bgm_ani_update_at === null;
  value.title = row.bgm_ani_update_at === null ? "请先同步 Bangumi 元数据" : `点击编辑${label}: ${text}`;
  return value;
}
