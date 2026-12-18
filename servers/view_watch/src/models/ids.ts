
// servers/view_watch/src/models/ids.ts
// 描述有序动画 ID 视图, 保持数据库与 API 契约, 页面列顺序可独立调整.

/** 每个 ids.index 对应一行, bigint ID 和计数保留为十进制文本. */
export interface ViewIdsRow {
  /** 当前默认顺序主键, 保存新顺序后重新从 1 编号. */ index: number;
  /** 允许重复的 Bangumi 动画 ID. */ bgm_ani_id: number;
  /** 最小的关联 Dandanplay 动画 ID. */ ddp_ani_id: string | null;
  /** 最小的关联蜜柑订阅 ID. */ mikan_rss_id: number | null;
  /** Bangumi 原标题. */ bgm_ani_title: string | null;
  /** Bangumi 中文标题. */ bgm_ani_title_cn: string | null;
  /** Bangumi 放送日期, 不含时区. */ bgm_ani_airdate: string | null;
  /** 本地 Bangumi 剧集记录数. */ bgm_episode_count: string;
  /** 代表 Dandanplay 动画的标题. */ ddp_ani_title: string | null;
  /** 所有关联 Dandanplay 动画的本地剧集总数. */ ddp_episode_count: string;
  /** 代表蜜柑订阅的标题. */ mikan_rss_title: string | null;
  /** Bangumi 最近同步时间. */ bgm_ani_update_at: string | null;
  /** 代表 Dandanplay 动画最近同步时间. */ ddp_ani_update_at: string | null;
  /** 代表蜜柑订阅最近同步时间. */ mikan_rss_update_at: string | null;
  /** 全部 Dandanplay 动画关联数. */ ddp_anime_count: string;
  /** 全部蜜柑订阅关联数. */ mikan_rss_count: string;
  /** 用户维护的 24 位 RGB 行背景色, NULL 使用默认背景. */ color: number | null;
  /** 用户维护的动画分类, 同一 Bangumi ID 共享. */ class: string | null;
}

/** 数据库视图和 API 查询采用的规范字段顺序, 也是表格的默认列顺序. */
export const IDS_FIELDS = [
  "index", "bgm_ani_id", "ddp_ani_id", "mikan_rss_id",
  "bgm_ani_title", "bgm_ani_title_cn", "bgm_ani_airdate", "bgm_episode_count",
  "ddp_ani_title", "ddp_episode_count", "mikan_rss_title",
  "bgm_ani_update_at", "ddp_ani_update_at", "mikan_rss_update_at",
  "ddp_anime_count", "mikan_rss_count", "color", "class",
] as const satisfies readonly (keyof ViewIdsRow)[];

/** 需要在 PostgREST 中转为文本的 bigint 字段. */
export const IDS_BIGINT_FIELDS: ReadonlySet<keyof ViewIdsRow> = new Set([
  "ddp_ani_id", "bgm_episode_count", "ddp_episode_count", "ddp_anime_count", "mikan_rss_count",
]);

/** 动画 ID 页面的搜索, 排序和分页参数. */
export interface IdsQuery {
  /** 标题或完整 ID 搜索内容. */ search: string;
  /** 按白名单选择的排序字段. */ sort: keyof ViewIdsRow;
  /** 排序方向. */ direction: "asc" | "desc";
  /** 从零开始的页码. */ page: number;
  /** 每页显示的记录数. */ pageSize: number;
}

/** 动画 ID 页面的一页结果. */
export interface IdsPage {
  /** 当前页的独立 index 记录. */ items: ViewIdsRow[];
  /** 满足搜索条件的精确总数. */ total: number;
}

/** 样式保存接口返回的动画标识和最终字段值. */
export type IdsStyle = Pick<ViewIdsRow, "bgm_ani_id" | "color" | "class">;

/** 同一 Bangumi ID 的所有列表项共享的样式编辑草稿. */
export interface IdsStyleDraft {
  /** 开始编辑时的数据库值, 用于检测并发修改. */ original: IdsStyle;
  /** 当前编辑的字段, 避免分类失焦提交尚未确认的颜色. */ field: "color" | "class";
  /** 颜色输入文本, 空值表示清除颜色. */ color: string;
  /** 分类输入文本, 空白输入保存为 NULL. */ class: string;
  /** 是否存在尚未保存的字段修改. */ dirty: boolean;
  /** 是否正在提交此动画的样式. */ saving: boolean;
  /** 编辑校验或保存失败的具体原因. */ error: string | null;
}
