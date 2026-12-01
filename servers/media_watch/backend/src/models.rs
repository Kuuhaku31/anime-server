
// servers/media_watch/backend/src/models.rs
// 定义媒体元数据, 播放配置, 数据库弹幕和稳定缓存身份.

use std::path::PathBuf;

use anyhow::Result;
use md5::{Digest, Md5};
use serde::{Deserialize, Serialize};

#[cfg(test)]
#[path = "../tests/models.rs"]
mod tests;

/// 描述一个容器内的媒体流.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct StreamInfo {
    /// 容器内全局流索引, 不是数组下标.
    pub(crate) stream_index: i32,
    /// 流的编解码器名称.
    pub(crate) codec_name: String,
    /// 可选语言标签.
    pub(crate) language: Option<String>,
    /// 可选轨道标题.
    pub(crate) title: Option<String>,
    /// 是否为容器默认流.
    pub(crate) is_default: bool,
    /// 是否为强制字幕流.
    pub(crate) is_forced: bool,
    /// 仅供内部 HDR 转换使用的传递函数.
    #[serde(skip)]
    pub(crate) color_transfer: Option<String>,
}

impl StreamInfo {
    /// 判断字幕是否需要按位图叠加而不是文本烧录.
    pub(crate) fn is_bitmap(&self) -> bool {
        matches!(self.codec_name.as_str(), "hdmv_pgs_subtitle" | "dvd_subtitle" | "dvb_subtitle" | "xsub")
    }

    /// 判断视频是否需要 HDR 到 SDR 色调映射.
    pub(crate) fn is_hdr(&self) -> bool {
        matches!(self.color_transfer.as_deref(), Some("smpte2084" | "arib-std-b67"))
    }
}

/// 描述字幕渲染可使用的容器附件.
#[derive(Debug, Clone)]
pub(crate) struct Attachment {
    /// 附件在容器附件流中的顺序编号.
    pub(crate) ordinal: usize,
    /// 通过白名单检查的字体扩展名, 非字体附件为 None.
    pub(crate) font_extension: Option<String>,
}

/// 保存 ProcessManager 按路径实时探测的媒体信息.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct MediaMetadata {
    /// 归一化时间轴上的有效播放时长.
    pub(crate) duration: f64,
    /// ffprobe 返回的容器格式名称.
    pub(crate) format: String,
    /// 排除封面附件后的可播放视频流.
    pub(crate) video_streams: Vec<StreamInfo>,
    /// 可选择的音频流.
    pub(crate) audio_streams: Vec<StreamInfo>,
    /// 可选择的内嵌字幕流.
    pub(crate) subtitle_streams: Vec<StreamInfo>,
    /// 供内部音视频时间轴归零使用的容器起点.
    #[serde(skip)]
    pub(crate) start_time: f64,
    /// 供内部字幕渲染使用的字体附件信息.
    #[serde(skip)]
    pub(crate) attachments: Vec<Attachment>,
}

/// 保存同一媒体内容的播放进度和流偏好.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, sqlx::FromRow)]
#[serde(deny_unknown_fields)]
pub(crate) struct MediaConfigs {
    /// 上次播放的绝对秒数, None 表示没有记录.
    pub(crate) position: Option<f64>,
    /// 上次选择的视频全局流索引.
    pub(crate) video_stream_index: Option<i32>,
    /// 上次选择的可选音频全局流索引.
    pub(crate) audio_stream_index: Option<i32>,
    /// 上次选择的可选字幕全局流索引.
    pub(crate) subtitle_stream_index: Option<i32>,
}


/// 描述可直接发送给浏览器的单条数据库弹幕.
#[derive(Debug, Serialize)]
pub(crate) struct DanmakuComment {
    /// 弹幕应出现的有限非负播放秒数.
    pub(crate) time: f64,
    /// 数据库中的弹幕模式编号.
    pub(crate) mode: u32,
    /// 24 位 RGB 颜色值.
    pub(crate) color: u32,
    /// 弹幕发送者 ID, 缺失时为空字符串.
    pub(crate) sender: String,
    /// 弹幕 cid 的十进制文本表示.
    pub(crate) comment_id: Option<String>,
    /// 弹幕正文, 缺失时为空字符串.
    pub(crate) content: String,
}

/// 按媒体路径请求构建缓存, 不向后端传递等待位置或编码参数.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PlaybackQuery {
    /// 要转码的容器内媒体路径.
    pub(crate) path: PathBuf,
    /// 请求的视频全局流索引, 缺省时使用配置或首条视频流.
    pub(crate) video_stream_index: Option<i32>,
    /// 请求的音频索引, 缺省继承偏好, 显式 null 关闭音频.
    #[serde(default, deserialize_with = "track_choice")]
    pub(crate) audio_stream_index: Option<Option<i32>>,
    /// 请求的字幕索引, 缺省继承偏好, 显式 null 关闭字幕.
    #[serde(default, deserialize_with = "track_choice")]
    pub(crate) subtitle_stream_index: Option<Option<i32>>,
}

/// 以固定字段顺序定义缓存身份和 instance.json 的唯一格式.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CacheSpec {
    /// 源媒体完整内容的 SHA-256 十六进制标识.
    pub(crate) media_id: String,
    /// 实际使用的视频流索引.
    pub(crate) video_stream_index: i32,
    /// 实际使用的可选音频流索引.
    pub(crate) audio_stream_index: Option<i32>,
    /// 实际使用的可选字幕流索引.
    pub(crate) subtitle_stream_index: Option<i32>,
    /// 缓存和编码契约版本.
    pub(crate) version: String,
}

impl CacheSpec {
    /// 根据数据库确认的 SHA-256 身份和流选择构造缓存描述.
    pub(crate) fn new(
        media_id: String, video_stream_index: i32, audio_stream_index: Option<i32>,
        subtitle_stream_index: Option<i32>, version: String,
    ) -> Self {
        Self { media_id, video_stream_index, audio_stream_index, subtitle_stream_index, version }
    }

    /// 从磁盘实例描述恢复稳定身份, 不依赖源路径仍然存在.
    pub(crate) fn from_descriptor(bytes: &[u8]) -> Result<Self, serde_json::Error> {
        serde_json::from_slice(bytes)
    }

    /// 对固定顺序且保留显式 null 的身份 JSON 计算缓存句柄 MD5.
    pub(crate) fn handle_id(&self) -> Result<String, serde_json::Error> {
        Ok(format!("{:x}", Md5::digest(self.descriptor()?)))
    }

    /// 序列化全部身份字段, 不包含路径, 播放位置或线程数.
    pub(crate) fn descriptor(&self) -> Result<Vec<u8>, serde_json::Error> {
        serde_json::to_vec(self)
    }
}

/// 区分 JSON 中未提供轨道字段与显式 null.
fn track_choice<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Option<i32>>, D::Error> {
    Option::<i32>::deserialize(deserializer).map(Some)
}
