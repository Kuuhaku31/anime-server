
// servers/media_watch/backend/src/process/scheduler.rs
// 串行调度缓存生成, 播放项可抢占后台任务且后台任务保留排队位置.

use std::{collections::VecDeque, sync::{Arc, Mutex}};

use anyhow::{ensure, Result};
use tokio::sync::watch;

use super::{cancelled, check_cancel, ProcessManager};

/// 只保存调度标识和通知通道, 不持有管理器或缓存实例.
#[derive(Default)]
pub(super) struct GenerationScheduler {
    /// 优先项, 排队顺序和当前执行者的原子状态.
    state: Mutex<QueueState>,
    /// 队列或优先级变化时唤醒所有等待者.
    changed: watch::Sender<()>,
}

/// 保存一个缓存生成任务在整个排队和续接期间的登记.
pub(crate) struct GenerationTicket {
    /// 当前任务的唯一缓存句柄标识.
    handle_id: String,
    /// 与其他任务共享的调度状态.
    scheduler: Arc<GenerationScheduler>,
}

/// 单次生成尝试的独占执行权, 进程回收后才释放.
pub(crate) struct GenerationTurn {
    /// 当前执行任务的缓存句柄标识.
    handle_id: String,
    /// 释放执行权和检查抢占请求所需的共享状态.
    scheduler: Arc<GenerationScheduler>,
}

impl ProcessManager {
    /// 登记唯一缓存任务并保留 FIFO 位置, 不阻塞调用线程.
    pub(crate) fn generation(&self, handle_id: &str) -> Result<GenerationTicket> {
        let mut state = self.generation.state.lock().expect("generation queue poisoned");
        ensure!(!state.waiting.iter().any(|id| id == handle_id), "cache generation already registered");
        state.waiting.push_back(handle_id.to_owned());
        self.generation.changed.send_replace(());
        Ok(GenerationTicket { handle_id: handle_id.to_owned(), scheduler: self.generation.clone() })
    }

    /// 设置最近一次播放选择, 完成或未排队的缓存不会阻塞后台队列.
    pub(crate) fn prioritize(&self, handle_id: &str) {
        self.generation.state.lock().expect("generation queue poisoned").preferred = Some(handle_id.to_owned());
        self.generation.changed.send_replace(());
    }
}

impl GenerationTicket {
    /// 等待优先级和独占执行权, 取消时不保留任何执行资源.
    pub(crate) async fn acquire(&self, cancel: &mut watch::Receiver<bool>) -> Result<GenerationTurn> {
        let mut changed = self.scheduler.changed.subscribe();
        loop {
            check_cancel(cancel)?;
            {
                let mut state = self.scheduler.state.lock().expect("generation queue poisoned");
                if state.active.is_none() && state.next() == Some(&self.handle_id) {
                    state.active = Some(self.handle_id.clone());
                    return Ok(GenerationTurn { handle_id: self.handle_id.clone(), scheduler: self.scheduler.clone() });
                }
            }
            tokio::select! {
                biased;
                _ = cancelled(cancel) => return Err(super::Cancelled.into()),
                _ = changed.changed() => {},
            }
        }
    }
}

impl GenerationTurn {
    /// 只在其他已排队播放项需要资源时抢占, 普通后台入队不会中断当前编码.
    pub(crate) async fn preempted(&self) {
        let mut changed = self.scheduler.changed.subscribe();
        loop {
            {
                let state = self.scheduler.state.lock().expect("generation queue poisoned");
                if state.preferred.as_ref().is_some_and(|preferred| preferred != &self.handle_id
                    && state.waiting.iter().any(|id| id == preferred)) { return; }
            }
            if changed.changed().await.is_err() { return; }
        }
    }
}

impl Drop for GenerationTicket {
    /// 完成, 失败或取消时退出队列, 允许下一项自动获得执行权.
    fn drop(&mut self) {
        let mut state = self.scheduler.state.lock().expect("generation queue poisoned");
        state.waiting.retain(|id| id != &self.handle_id);
        self.scheduler.changed.send_replace(());
    }
}

impl Drop for GenerationTurn {
    /// 编码进程及临时文件回收完成后归还执行权.
    fn drop(&mut self) {
        let mut state = self.scheduler.state.lock().expect("generation queue poisoned");
        if state.active.as_ref() == Some(&self.handle_id) { state.active = None; }
        self.scheduler.changed.send_replace(());
    }
}

/// 保存任务的原始排队顺序, 不因抢占重排后台任务.
#[derive(Default)]
struct QueueState {
    /// 最近一次明确选择播放的缓存.
    preferred: Option<String>,
    /// 所有尚未完成的任务, 包含当前执行项.
    waiting: VecDeque<String>,
    /// 持有执行权的缓存, 任意时刻最多一个.
    active: Option<String>,
}

impl QueueState {
    /// 优先选择仍在队列中的播放项, 否则保持 FIFO.
    fn next(&self) -> Option<&String> {
        self.preferred.as_ref().and_then(|preferred| self.waiting.iter().find(|id| *id == preferred))
            .or_else(|| self.waiting.front())
    }
}
