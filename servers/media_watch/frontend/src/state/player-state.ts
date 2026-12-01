
// servers/media_watch/frontend/src/state/player-state.ts
// 定义 PostgreSQL 媒体索引, 弹幕查询和缓存状态的前后端契约.

/** 描述容器内的单个媒体流. */
export interface StreamInfo {
  /** 容器内的全局流索引, 不等于数组下标. */
  stream_index: number;
  /** 编解码器名称. */
  codec_name: string;
  /** 可选语言标签. */
  language: string | null;
  /** 可选轨道标题. */
  title: string | null;
  /** 是否为默认流. */
  is_default: boolean;
  /** 是否为强制字幕. */
  is_forced: boolean;
}
/** 描述实时探测的媒体元数据. */
export interface MediaMetadata {
  /** 原媒体有效播放时长秒数. */
  duration: number;
  /** 媒体容器格式. */
  format: string;
  /** 可播放视频流. */
  video_streams: StreamInfo[];
  /** 可选音频流. */
  audio_streams: StreamInfo[];
  /** 可选字幕流. */
  subtitle_streams: StreamInfo[];
}

/** 描述数据库中的共享播放配置. */
export interface MediaConfigs {
  /** 上次播放位置, null 表示没有记录. */
  position: number | null;
  /** 保存的视频流偏好. */
  video_stream_index: number | null;
  /** 保存的可选音频流偏好. */
  audio_stream_index: number | null;
  /** 保存的可选字幕流偏好. */
  subtitle_stream_index: number | null;
}

/** 组合媒体元数据和共享配置. */
export interface MediaInfo {
  /** 当前路径的实时探测信息. */
  metadata: MediaMetadata;
  /** 当前内容身份的持久化播放配置. */
  configs: MediaConfigs;
}

/** 描述媒体列表中数据库登记的路径, 文件大小和播放配置. */
export interface MediaEntry {
  /** 数据库内容记录 ID. */
  file_id: string;
  /** 容器内媒体路径. */
  path: string;
  /** 数据库登记的媒体大小字节数. */
  file_size: number;
  /** 同内容路径共享的播放配置. */
  configs: MediaConfigs;
  /** 同内容路径共享的 DandanPlay 剧集 ID, null 表示尚未关联. */
  episode_id: number | null;
  /** 数据库中已关联动画的季度标题. */
  anime_title: string | null;
  /** 数据库中已关联的剧集号. */
  episode_number: string | null;
  /** 数据库中已关联的剧集标题. */
  episode_title: string | null;
}

/** 描述可直接显示的单条弹幕, 标识字符串不丢失大整数精度. */
export interface DanmakuComment {
  /** 应出现的有限非负播放秒数. */
  time: number;
  /** 原始弹幕模式编号. */
  mode: number;
  /** 24 位十进制 RGB 颜色值. */
  color: number;
  /** 上游发送者 ID. */
  sender: string;
  /** 原始 cid 的字符串表示, 缺失时为 null. */
  comment_id: string | null;
  /** 原始弹幕内容, 仅作为纯文本显示. */
  content: string;
}

/** 描述服务端环境配置提供的画面弹幕默认设置. */
export interface DanmakuSettings {
  /** 是否在视频画面显示已加载弹幕. */
  enabled: boolean;
  /** 使用 CSS 像素表示的字号. */
  font_size: number;
  /** 文字边缘描边宽度, 0 表示关闭. */
  outline_width: number;
  /** 填充和描边共用的不透明度. */
  opacity: number;
  /** 滚动弹幕从顶部向下可使用的画面百分比. */
  display_area_percent: number;
  /** 加到视频时间的秒数, 正值让弹幕提前出现. */
  time_offset_seconds: number;
}

/** 描述浏览器可读取的公开配置, 不包含服务端凭据或进程预算. */
export interface WebConfig {
  /** 默认页面主题是否为深色. */
  default_dark_mode: boolean;
  /** 服务端环境变量配置的弹幕默认值. */
  danmaku: DanmakuSettings;
  /** 允许执行媒体索引的文件夹标识. */
  folder_ids: string[];
}

/** 描述媒体索引任务的阶段状态. */
export interface MediaIndexTask {
  /** 当前进程内唯一的任务标识. */
  task_id: string;
  /** 本次任务选择的文件夹标识. */
  folder_ids: string[];
  /** 当前任务状态. */
  status: "running" | "cancelling" | "completed" | "completed_with_errors" | "failed" | "cancelled";
  /** 开始时间的 Unix 毫秒数. */
  started_at: number;
  /** 结束时间的 Unix 毫秒数, 未结束时为 null. */
  finished_at: number | null;
  /** 当前处理阶段. */
  phase: string;
  /** 当前处理文件夹标识. */
  folder_id: string | null;
  /** 当前处理媒体的逻辑相对路径. */
  related_path: string | null;
  /** 当前阶段已处理项目数. */
  completed: number;
  /** 当前阶段待处理项目数. */
  total: number;
  /** 已读取媒体字节数. */
  bytes_processed: number;
  /** 扫描发现的文件数. */
  paths_scanned: number;
  /** 新增或更新的数据库路径数. */
  paths_synced: number;
  /** 删除的过期路径数. */
  paths_deleted: number;
  /** 成功索引的媒体数. */
  hashes_succeeded: number;
  /** 失败媒体数. */
  hashes_failed: number;
  /** 有限数量的失败详情. */
  failures: Array<{
    /** 失败媒体所在的文件夹标识. */
    folder_id: string;
    /** 失败媒体的逻辑相对路径. */
    related_path: string;
    /** 不含宿主机绝对路径的错误摘要. */
    message: string;
  }>;
}

/** 描述播放器已获取元数据的媒体路径. */
export type PlaybackMedia = [path: string, info: MediaInfo];

/** 保存服务端确认的三类实际流索引. */
export interface StreamSelection {
  /** 实际选择的视频流索引. */
  video_stream_index: number;
  /** 实际选择的音频流索引, null 表示关闭. */
  audio_stream_index: number | null;
  /** 实际选择的字幕流索引, null 表示关闭. */
  subtitle_stream_index: number | null;
}

/** 提交按路径构建缓存的请求, 目标位置只由控制器本地维护. */
export interface PlaybackQuery {
  /** 要构建缓存的容器内媒体路径. */
  path: string;
  /** 请求的视频流, 缺省继承配置或默认选择. */
  video_stream_index?: number;
  /** 请求的音频流, 显式 null 关闭. */
  audio_stream_index?: number | null;
  /** 请求的字幕流, 显式 null 关闭. */
  subtitle_stream_index?: number | null;
}

/** 描述转码 worker 的许可占用, 不代表 CPU 使用率或浏览器解码开销. */
export interface WorkerResources {
  /** 活动转码 worker 占用的编码名额. */
  encoder_slots: number;
  /** 活动转码 worker 占用的媒体进程名额. */
  process_slots: number;
  /** 当前占用的 FFmpeg 编码线程预算. */
  ffmpeg_threads: number;
}

/** 描述服务端计算稳定缓存标识使用的实际流选择和编码契约. */
export interface CacheSpec extends StreamSelection {
  /** 源媒体内容标识, 不由前端计算. */
  media_id: string;
  /** 编码和续接契约版本. */
  version: string;
}

/** 前端缓存 Map 中的一条记录, 只使用 handle_id 作为主键. */
export interface CacheEntry {
  /** 稳定缓存标识, 不作为授权凭证. */
  handle_id: string;
  /** 服务端确认的实际流选择和媒体身份. */
  spec: CacheSpec;
  /** 当前缓存生命周期阶段. */
  phase: "loading" | "completed" | "ready" | "failed" | "stopping" | "running";
  /** 服务端已验证的连续前缀终点, 不是浏览器缓冲. */
  buffered_until: number;
  /** 恢复或生成失败的诊断, 正常状态为 null. */
  error: string | null;
  /** 当前转码 worker 占用. */
  resources: WorkerResources;
  /** 稳定选择的现存源路径, null 时不能播放或重试. */
  source_path: string | null;
}

/** 描述全部缓存条目. */
export interface CacheList {
  /** 按 handle_id 排序的缓存条目. */
  entries: CacheEntry[];
}

/** 构建响应不创建会话, 播放器直接使用返回的 handle_id. */
export interface CacheBuild {
  /** 新建或复用的缓存条目. */
  cache: CacheEntry;
  /** 重新探测的媒体元数据. */
  media_meta: MediaMetadata;
  /** 后端当前读取的播放配置. */
  media_configs: MediaConfigs;
}
