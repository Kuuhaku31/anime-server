
// servers/view_watch/src/ui/ids-color-dialog.ts
// 提供颜色选择和十六进制编辑窗口, 支持 Enter 连续编辑及确认, 应用和取消.

import type { ViewIdsRow } from "../models/ids.ts";
import { IdsStore } from "../state/ids-store.ts";
import { colorHex } from "../utils/color.ts";
import { button, element } from "../utils/dom.ts";
import { finishIdsClassEditing } from "./ids-style-editor.ts";

/** 页面共用的颜色窗口及其打开入口. */
export interface IdsColorDialog {
  /** 挂载到页面的原生模态窗口, 不随表格重绘而重建. */
  element: HTMLDialogElement;
  /** 打开指定记录的共享颜色草稿. */
  open: (row: ViewIdsRow) => Promise<void>;
}

/** 创建单个颜色窗口, 仅在保存成功后关闭或更新应用快照. */
export function idsColorDialog(store: IdsStore): IdsColorDialog {
  const dialog = element("dialog", undefined, "ids-color-dialog");
  const title = element("h2", "动画颜色");
  title.id = "ids-color-dialog-title";
  dialog.setAttribute("aria-labelledby", title.id);
  const pickerLabel = element("label", "选择颜色", "ids-color-field");
  const picker = element("input");
  picker.type = "color";
  picker.setAttribute("aria-label", "颜色选择器");
  pickerLabel.append(picker);
  const textLabel = element("label", "颜色代码", "ids-color-field");
  const text = element("input");
  text.type = "text";
  text.placeholder = "#rrggbb";
  text.autocomplete = "off";
  text.spellcheck = false;
  text.setAttribute("aria-label", "颜色代码");
  textLabel.append(text);
  const help = element("p", "支持 #rrggbb, 留空使用默认背景. Enter 保存并编辑下一行.", "muted");
  help.id = "ids-color-dialog-help";
  text.setAttribute("aria-describedby", help.id);
  const error = element("p", "", "error");
  error.setAttribute("role", "alert");
  error.hidden = true;
  const status = element("p", "", "muted");
  status.setAttribute("role", "status");
  const cancel = button("取消", close);
  const confirm = button("确认", () => { void save(true); }, "primary");
  const apply = button("应用", () => { void save(false); });
  const actions = element("div", undefined, "ids-color-dialog-actions");
  actions.append(cancel, confirm, apply);
  dialog.append(title, pickerLabel, textLabel, help, error, status, actions);
  /** 当前编辑动画的共享草稿标识. */
  let animeId: number | null = null;
  /** 关闭窗口后恢复焦点的具体记录, 不混淆重复动画行. */
  let rowIndex: number | null = null;
  /** 仅接受从窗口外开始并结束的点击, 不把拖动选色误判为提交. */
  let outsidePress = false;

  /** 同步控件和错误状态, 保留窗口与输入节点以避免打断选色. */
  function render(): void {
    if (animeId === null) return;
    const draft = store.styleDrafts.get(animeId);
    if (!draft || draft.field !== "color") { close(); return; }
    if (text.value !== draft.color) text.value = draft.color;
    picker.value = /^#[0-9a-f]{6}$/i.test(draft.color.trim())
      ? draft.color.trim().toLowerCase() : colorHex(draft.original.color) || "#000000";
    picker.disabled = text.disabled = cancel.disabled = confirm.disabled = apply.disabled = store.loading || store.writing;
    dialog.setAttribute("aria-busy", String(draft.saving));
    error.textContent = draft.error ?? "";
    error.hidden = !draft.error;
    text.setAttribute("aria-invalid", String(!!draft.error));
  }

  /** 关闭并丢弃未应用的颜色草稿, 已成功应用的数据不会回滚. */
  function close(): void {
    if (store.writing) return;
    const id = animeId;
    const index = rowIndex;
    animeId = null;
    rowIndex = null;
    outsidePress = false;
    dialog.close();
    if (id !== null && store.styleDrafts.has(id)) store.cancelStyle(id);
    if (index !== null) {
      dialog.closest(".ids-table-panel")
        ?.querySelector<HTMLButtonElement>(`tr[data-index="${index}"] button[data-style-field="color"]`)
        ?.focus({ preventScroll: true });
    }
  }

  /** 确认与外部点击保存后关闭, Enter 继续下一行, 应用只更新颜色及旧值快照. */
  async function save(closeAfter: boolean, advance = false): Promise<void> {
    if (animeId === null || store.loading || store.writing) return;
    const index = rowIndex;
    if (!await store.saveStyle(animeId, true)) {
      text.focus({ preventScroll: true });
      return;
    }
    if (closeAfter) {
      close();
      if (advance && index !== null) {
        const next = store.showNextStyleRow(index);
        if (next) await open(next);
      }
    } else status.textContent = "已应用.";
  }

  /** 开始编辑指定动画, 保留同动画已有草稿并聚焦颜色代码. */
  async function open(row: ViewIdsRow): Promise<void> {
    if (!await finishIdsClassEditing(store)) return;
    if (!store.editStyle(row, "color")) return;
    animeId = row.bgm_ani_id;
    rowIndex = row.index;
    title.textContent = `动画 ${animeId} 的颜色`;
    status.textContent = "";
    render();
    if (!dialog.open) dialog.showModal();
    text.focus();
    text.select();
  }

  /** 更新共享颜色草稿, 保持选色控件与颜色代码同步. */
  function change(value: string): void {
    if (animeId === null) return;
    store.changeStyle(animeId, "color", value);
    status.textContent = "";
    render();
  }

  /** 按实际窗口边界判定外部点击, 窗口内部留白不触发保存. */
  function isOutside(event: MouseEvent): boolean {
    const bounds = dialog.getBoundingClientRect();
    return event.clientX < bounds.left || event.clientX > bounds.right
      || event.clientY < bounds.top || event.clientY > bounds.bottom;
  }

  picker.addEventListener("input", () => change(picker.value));
  text.addEventListener("input", () => change(text.value));
  text.addEventListener("keydown", (event) => {
    if (!event.isComposing && event.key === "Enter") {
      event.preventDefault();
      if (!event.repeat) void save(true, true);
    }
  });
  dialog.addEventListener("cancel", (event) => { event.preventDefault(); close(); });
  dialog.addEventListener("pointerdown", (event) => { outsidePress = isOutside(event); });
  dialog.addEventListener("click", (event) => {
    const shouldSave = outsidePress && isOutside(event);
    outsidePress = false;
    if (shouldSave) void save(true);
  });
  store.addEventListener("change", render);
  return { element: dialog, open };
}
