
// library/src/kg/ddp_danmaku.rs
// 共享单集 Dandanplay 弹幕解析和 PostgreSQL 事务同步.

use std::collections::HashMap;

use anyhow::{Context, Result, bail};
use postgres::Client;
use serde_json::Value;

use crate::danmaku::{self, DANMAKU_COMMENT_MODE_DEFAULT, DanmakuComment};
use crate::dandanplay::{DdpApiClient, DdpEpiId};

use super::utils;

type DanmakuCommentDTO = (DanmakuComment, Option<String>); // 包含 DanmakuComment 和原始 p 字段的可选字符串


/// 按正整数剧集 ID 请求完整弹幕并事务 upsert, 不要求本地已有剧集元数据.
pub fn sync_episode(client: &DdpApiClient, db: &mut Client, episode_id: DdpEpiId) -> Result<u64> {
    let body = client.danmaku(episode_id, 0).with_context(|| format!("获取剧集 {episode_id} 的弹幕失败"))?;
    let comments = parse_response(&body)?;
    upsert_comments_to_db(db, episode_id, &comments)
}

/// 校验 API 数量和弹幕 ID, 无效 p 字段使用默认模式和颜色.
/// 输入 Dandanplay 弹幕 API 响应的 JSON 字符串.
/// 输出 包含 DanmakuComment 和原始 p 字段的元组列表.
fn parse_response(body: &str) -> Result<Vec<DanmakuCommentDTO>> {

    // 解析 JSON 响应为 Value 对象.
    let response: Value = serde_json::from_str(body).context("解析 Dandanplay 弹幕 JSON 失败")?;
    let object = response.as_object().context("Dandanplay 弹幕响应必须是 JSON 对象")?;
    if object.get("success").and_then(Value::as_bool) == Some(false)
    || object.get("errorCode").is_some_and(|v| v.as_i64() != Some(0))
    { bail!("Dandanplay 弹幕 API 返回失败"); }

    // 提取 comments 数组, 如果不存在或为 null 则视为空数组.
    let values = match object.get("comments") {
        None | Some(Value::Null) => &[][..],
        Some(Value::Array(comments)) => comments.as_slice(),
        Some(value) => bail!("弹幕响应 comments 必须是数组或 null, 实际为 {value}"),
    };

    // 遍历 comments 数组, 解析每条弹幕的参数, 并去重
    let mut seen: HashMap<u64, DanmakuCommentDTO> = HashMap::with_capacity(values.len());
    for (index, value) in values.iter().enumerate() {

        let comment    = value.as_object().with_context(|| format!("comments[{index}] 必须是对象"))?;
        let comment_id = utils::required_i64(comment.get("cid"), &format!("comments[{index}].cid"))?;
        let comment_id = u64::try_from(comment_id).with_context(|| format!("comments[{index}].cid 不能为负数"))?;

        // 尝试插入到 seen 集合, 如果已经存在则跳过
        if seen.contains_key(&comment_id) { continue }

        // 提取原始 p 字段和弹幕内容.
        let raw_p_str = match comment.get("p") { Some(Value::String(v)) => Some(v.clone()), _ => None };
        let content   = match comment.get("m") { Some(Value::String(v)) => Some(v.clone()), _ => None };

        // 解析弹幕参数, 无效时使用默认值.
        let (appear_time, mode, color, sender_id) =raw_p_str.as_deref()
        .and_then(|value| {

            // 必须恰好包含四个字段.
            let mut parts = value.split(',');
            let (time, mode, color, sender) =
            (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
            if parts.next().is_some() { return None }

            // 解析时间, 模式, 颜色, 发送者 ID
            let time = time.parse::<f64>().ok();
            let mode = mode.parse::<u8>().ok().unwrap_or(DANMAKU_COMMENT_MODE_DEFAULT);
            let color = if let Some(color) = color.parse::<i32>().ok() {
               [(color >> 16) as u8, (color >> 8) as u8, color as u8]
            }
            else { [255; 3] };
            // 如果 sender 为空字符串, 则视为 None
            let sender = if sender.is_empty() { None } else { Some(sender.to_owned()) };

            Some((time, mode, color, sender))
        })
        .unwrap_or((None, DANMAKU_COMMENT_MODE_DEFAULT, [255; 3], None));

        let comment = DanmakuComment { comment_id, appear_time, mode, color, sender_id, content };
        seen.insert(comment_id, (comment, raw_p_str));
    }

    // 把 seen 转换为 Vec<DanmakuCommentDTO>
    Ok(seen.into_iter().map(|(_, dto)| dto).collect::<Vec<DanmakuCommentDTO>>())
}


/// 在单集事务中保存全部弹幕, 保留未被本次 API 返回的历史行.
fn upsert_comments_to_db(
    db:         &mut Client,          // 数据库客户端
    episode_id: DdpEpiId,             // 剧集 ID
    comments:   &[DanmakuCommentDTO]  // 弹幕列表
) -> Result<u64> {

    if comments.is_empty() { return Ok(0) }

    let mut transaction = db.transaction().context("开始弹幕同步事务失败")?;
    let statement = transaction.prepare(utils::sql!("ddp/upsert_danmaku.sql")).context("准备弹幕 upsert 失败")?;

    // 遍历每条弹幕, 执行 upsert 操作
    let mut affected = 0u64;
    for (comment, raw_p) in comments {

        let epi_id = episode_id as i64;
        let cid = match i64::try_from(comment.comment_id) {
            Ok(i) => i,
            Err(_) => {
                eprintln!("弹幕 ID {} 超出 PostgreSQL bigint 范围", comment.comment_id);
                continue; // 单条转换失败, 不影响整体事务
            }
        };
        let mode = i16::from(comment.mode);
        let color = danmaku::color_to_i32(comment.color);

        // 单条写入失败时返回错误, 整个事务回滚.
        affected += transaction.execute(&statement,
        &[
            &epi_id,                // Dandanplay Episode ID
            &cid,                   // 弹幕 ID
            &comment.appear_time,   // 弹幕出现时间
            &mode,                  // 弹幕模式
            &color,                 // 弹幕颜色
            &comment.sender_id,     // 弹幕发送者 ID
            &comment.content,       // 弹幕正文
            raw_p,                  // 原始弹幕参数字符串
        ])
        .with_context(|| format!("写入弹幕 {} 失败", comment.comment_id))?;
    }

    transaction.commit().context("提交弹幕同步事务失败")?;
    Ok(affected)
}
