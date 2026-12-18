
// servers/view_watch/src/utils/color.ts
// 校验可空的 24 位 RGB 整数, 并与颜色输入使用的十六进制文本互转.

/** 判断数据库颜色是否为空或有效的 24 位 RGB 整数. */
export function isRgbColor(value: unknown): value is number | null {
  return value === null || (typeof value === "number" && Number.isInteger(value)
    && value >= 0 && value <= 0xffffff);
}

/** 将有效 RGB 整数转为小写六位十六进制文本, NULL 使用空输入表示. */
export function colorHex(value: number | null): string {
  return value === null ? "" : `#${value.toString(16).padStart(6, "0")}`;
}

/** 解析颜色输入, 空文本清除颜色, 非法文本明确报错. */
export function parseColor(value: string): number | null {
  const text = value.trim();
  if (!text) return null;
  if (!/^#[0-9a-f]{6}$/i.test(text)) throw new Error("颜色必须为 #rrggbb 格式, 留空表示 NULL.");
  return Number.parseInt(text.slice(1), 16);
}
