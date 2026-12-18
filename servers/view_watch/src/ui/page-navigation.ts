
// servers/view_watch/src/ui/page-navigation.ts
// 统一三个管理页面的导航链接和当前页面标识.

import { element } from "../utils/dom.ts";

/** 构建包含文件, 剧集和动画 ID 的页面导航. */
export function pageNavigation(current: "/" | "/episodes" | "/ids"): HTMLElement {
  const nav = element("nav", undefined, "page-nav");
  nav.setAttribute("aria-label", "页面导航");
  for (const [path, label] of [["/", "文件和种子"], ["/episodes", "观看剧集"], ["/ids", "动画 ID"]]) {
    const anchor = element("a", label);
    anchor.href = path;
    if (path === current) anchor.setAttribute("aria-current", "page");
    nav.append(anchor);
  }
  return nav;
}
