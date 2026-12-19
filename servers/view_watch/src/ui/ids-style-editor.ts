
// servers/view_watch/src/ui/ids-style-editor.ts
// 常驻显示颜色色块与分类输入框, 支持单击及 Enter 连续编辑并共享同动画状态.

import type { ViewIdsRow } from "../models/ids.ts";
import { IdsStore } from "../state/ids-store.ts";
import { colorHex } from "../utils/color.ts";
import { element } from "../utils/dom.ts";

/** 创建常驻颜色和分类控件, 不再为表项添加保存或取消按钮. */
export function idsStyleCells(
  row: ViewIdsRow, store: IdsStore, openColor: (row: ViewIdsRow) => Promise<void>,
): HTMLTableCellElement[] {
  const colorCell = element("td");
  const classCell = element("td", undefined, "ids-class-editor");
  const draft = store.styleDrafts.get(row.bgm_ani_id);
  const disabled = store.loading || store.writing || row.bgm_ani_update_at === null;
  const swatch = element("button", undefined, "ids-color-swatch");
  swatch.type = "button";
  swatch.disabled = disabled;
  swatch.draggable = false;
  swatch.dataset.styleField = "color";
  swatch.setAttribute("aria-label", `编辑动画 ${row.bgm_ani_id} 的颜色`);
  swatch.setAttribute("aria-haspopup", "dialog");
  swatch.setAttribute("aria-keyshortcuts", "Enter Space F2");
  swatch.title = row.bgm_ani_update_at === null ? "请先同步 Bangumi 元数据"
    : `单击编辑颜色: ${colorHex(row.color) || "未指定颜色"}`;
  if (row.color !== null) swatch.style.setProperty("--ids-swatch-color", colorHex(row.color));
  swatch.addEventListener("pointerdown", preserveClassFocus);
  swatch.addEventListener("click", () => { void openColor(row); });
  swatch.addEventListener("keydown", (event) => {
    if (event.isComposing || !["Enter", " ", "F2"].includes(event.key)) return;
    event.preventDefault();
    void openColor(row);
  });
  colorCell.append(swatch);

  const classInput = element("input");
  classInput.type = "text";
  classInput.value = draft?.field === "class" ? draft.class : row.class ?? "";
  classInput.placeholder = "未分类";
  classInput.readOnly = draft?.field !== "class";
  classInput.disabled = disabled;
  classInput.autocomplete = "off";
  classInput.draggable = false;
  classInput.dataset.styleField = "class";
  classInput.dataset.styleId = String(row.bgm_ani_id);
  classInput.setAttribute("aria-label", `动画 ${row.bgm_ani_id} 的分类`);
  classInput.setAttribute("aria-keyshortcuts", "Enter F2 Escape");
  classInput.setAttribute("aria-invalid", String(draft?.field === "class" && !!draft.error));
  classInput.title = row.bgm_ani_update_at === null ? "请先同步 Bangumi 元数据"
    : "单击编辑分类, Enter 保存并编辑下一行, 移开焦点保存, Escape 取消";
  classInput.className = "ids-class-input";

  /** 单击或键盘激活后聚焦分类输入框, 已在编辑时保留原有光标和选择. */
  const editClass = async (): Promise<void> => {
    if (!classInput.readOnly && document.activeElement === classInput) return;
    const body = classInput.closest("tbody");
    if (!await finishIdsClassEditing(store, row.bgm_ani_id)) return;
    if (!store.editStyle(row, "class")) return;
    const input = body?.querySelector<HTMLInputElement>(`tr[data-index="${row.index}"] input[data-style-field="class"]`);
    input?.focus({ preventScroll: true });
    input?.select();
  };
  /** Enter 保存成功后编辑下一条记录, 失败时恢复当前输入焦点, 末尾只结束编辑. */
  const saveClassAndAdvance = async (): Promise<void> => {
    const body = classInput.closest("tbody");
    classInput.readOnly = true;
    const saved = await store.saveStyle(row.bgm_ani_id);
    const next = saved ? store.showNextStyleRow(row.index) : null;
    if (next && !store.editStyle(next, "class")) return;
    const input = body?.querySelector<HTMLInputElement>(`tr[data-index="${next?.index ?? row.index}"] input[data-style-field="class"]`);
    input?.focus();
    if (next) input?.select();
  };
  classInput.addEventListener("pointerdown", preserveClassFocus);
  classInput.addEventListener("click", () => { void editClass(); });
  classInput.addEventListener("input", () => {
    store.changeStyle(row.bgm_ani_id, "class", classInput.value);
    for (const input of document.querySelectorAll<HTMLInputElement>(`input[data-style-id="${row.bgm_ani_id}"][data-style-field="class"]`)) {
      if (input.value !== classInput.value) input.value = classInput.value;
      input.setAttribute("aria-invalid", "false");
    }
    if (!store.styleDrafts.get(row.bgm_ani_id)?.error) {
      for (const error of document.querySelectorAll<HTMLElement>(`.ids-style-error[data-style-id="${row.bgm_ani_id}"]`)) {
        error.textContent = "";
        error.hidden = true;
      }
    }
  });
  classInput.addEventListener("keydown", (event) => {
    if (event.isComposing) return;
    if (classInput.readOnly && ["Enter", "F2"].includes(event.key)) {
      event.preventDefault();
      if (!event.repeat) void editClass();
    } else if (!classInput.readOnly && event.key === "Enter") {
      event.preventDefault();
      if (!event.repeat) void saveClassAndAdvance();
    } else if (!classInput.readOnly && event.key === "Escape") {
      event.preventDefault();
      classInput.readOnly = true;
      store.cancelStyle(row.bgm_ani_id);
    }
  });
  classInput.addEventListener("blur", (event) => {
    if (!classInput.isConnected || classInput.readOnly || store.loading || store.writing) return;
    if (event.relatedTarget instanceof HTMLInputElement
      && event.relatedTarget.dataset.styleId === String(row.bgm_ani_id)
      && event.relatedTarget.dataset.styleField === "class") return;
    void store.saveStyle(row.bgm_ani_id);
  });
  const error = element("span", draft?.field === "class" ? draft.error ?? "" : "", "error ids-style-error");
  error.dataset.styleId = String(row.bgm_ani_id);
  error.setAttribute("role", "alert");
  error.hidden = !error.textContent;
  classCell.append(classInput, error);
  return [colorCell, classCell];
}

/** 切换字段前保存当前分类, 失败时保留焦点, 同动画的分类控件之间不重复提交. */
export async function finishIdsClassEditing(store: IdsStore, nextClassId?: number): Promise<boolean> {
  const active = document.activeElement;
  if (!(active instanceof HTMLInputElement) || active.readOnly || active.dataset.styleField !== "class") return true;
  const id = Number(active.dataset.styleId);
  if (id === nextClassId) return true;
  const body = active.closest("tbody");
  const index = active.closest("tr")?.dataset.index;
  active.readOnly = true;
  const saved = await store.saveStyle(id);
  if (!saved && index) {
    body?.querySelector<HTMLInputElement>(`tr[data-index="${index}"] input[data-style-field="class"]`)
      ?.focus({ preventScroll: true });
  }
  return saved;
}

/** 按下其他字段时暂不触发分类失焦重绘, 由单击入口先保存再切换. */
function preserveClassFocus(event: PointerEvent): void {
  const active = document.activeElement;
  if (event.button !== 0 || !(active instanceof HTMLInputElement)
    || active.readOnly || active.dataset.styleField !== "class") return;
  const target = event.currentTarget;
  if (target instanceof HTMLInputElement && target.dataset.styleId === active.dataset.styleId) return;
  event.preventDefault();
}
