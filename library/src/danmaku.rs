
// library/src/danmaku.rs
// 提供统一的弹幕数据模型和 PostgreSQL 加载函数.

use anyhow::{Context, Result, bail};
use postgres::Client;
use serde::Serialize;

use crate::dandanplay::DdpEpiId;

/// 使用红, 绿, 蓝三个 8 位通道表示颜色.
pub type ColorDataU8 = [u8; 3];

pub(crate) fn color_to_i32(color: ColorDataU8) -> i32 {
    (i32::from(color[0]) << 16) | (i32::from(color[1]) << 8) | i32::from(color[2])
}

pub const DANMAKU_COMMENT_MODE_DEFAULT: u8 = 1;

/// 描述可发送给播放器或用于字幕渲染的一条弹幕.
#[derive(Debug, Clone)]
pub struct DanmakuComment {
    pub comment_id:  u64,            // Dandanplay 弹幕 ID
    pub appear_time: Option<f64>,    // 弹幕出现时间, 单位: 秒
    pub mode:        u8,             // 弹幕模式编号
    pub color:       ColorDataU8,    // 24 位 RGB 颜色值
    pub sender_id:   Option<String>, // 弹幕发送者 ID
    pub content:     Option<String>, // 弹幕正文
}

/// 从 PostgreSQL 加载剧集弹幕并校验播放器使用的字段.
pub fn load_danmaku(db: &mut Client, episode_id: DdpEpiId) -> Result<Vec<DanmakuComment>> {
    if episode_id == 0 {
        bail!("ddp_epi_id 必须是正整数");
    }
    let database_episode_id = i64::try_from(episode_id)
        .context("ddp_epi_id 超出 PostgreSQL bigint 范围")?;

    let rows = db
        .query(
            include_str!("../sql/ddp/select_danmaku.sql"),
            &[&database_episode_id],
        )
        .with_context(|| format!("查询剧集 {episode_id} 的数据库弹幕失败"))?;
    let mut comments = Vec::with_capacity(rows.len());

    for row in rows {
        let time: f64 = row.try_get("appear_time").context("读取弹幕出现时间失败")?;
        let mode: i32 = row.try_get("mode").context("读取弹幕模式失败")?;
        let color: i32 = row.try_get("color").context("读取弹幕颜色失败")?;
        let comment_id: i64 = row.try_get("comment_id").context("读取弹幕 ID 失败")?;
        if !time.is_finite() || time < 0.0
            || !matches!(mode, 1 | 4 | 5)
            || !(0..=0xFF_FFFF).contains(&color)
        {
            bail!("数据库弹幕字段无效");
        }

        comments.push(DanmakuComment {
            appear_time: Some(time),
            mode: u8::try_from(mode).context("弹幕模式超出支持范围")?,
            color: [
                ((color >> 16) & 0xFF) as u8,
                ((color >> 8) & 0xFF) as u8,
                (color & 0xFF) as u8,
            ],
            sender_id: row.try_get("sender_id").context("读取弹幕发送者失败")?,
            comment_id: u64::try_from(comment_id).context("弹幕 ID 不能为负数")?,
            content: row.try_get("content").context("读取弹幕正文失败")?,
        });
    }

    Ok(comments)
}


impl Serialize for DanmakuComment {

    fn serialize<S>(&self, s: S) -> std::result::Result<S::Ok, S::Error>
    where S: serde::Serializer
    {
        use serde::ser::SerializeStruct;
        let mut state = s.serialize_struct("DanmakuComment", 6)?;
        state.serialize_field("time", &self.appear_time)?;
        state.serialize_field("mode", &self.mode)?;
        let color = (u32::from(self.color[0]) << 16)
            | (u32::from(self.color[1]) << 8)
            | u32::from(self.color[2]);
        state.serialize_field("color", &color)?;
        state.serialize_field("sender", self.sender_id.as_deref().unwrap_or_default())?;
        state.serialize_field("comment_id", &self.comment_id.to_string())?;
        state.serialize_field("content", self.content.as_deref().unwrap_or_default())?;
        state.end()
    }
}