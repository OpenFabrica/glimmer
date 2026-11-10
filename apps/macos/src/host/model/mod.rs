//! 本地整句模型：后台加载、每键请求重排、结果到了重画当前页。
//!
//! 按键回调里永远只跑词级模型；每次查询后缺分的整句路径立刻送后台线程，打完由线程通知主队列来收，
//! 模型的意见在键后二三十毫秒到，只换候选窗口里的整句候选，用户翻过页或动过高亮就不打扰。前文优先用应用里光标前的文字（`refresh` 每次查询前给 Engine），应用给不出退回本会话历史。

use std::sync::Arc;
use std::sync::mpsc::{TryRecvError, channel};

use dispatch2::DispatchQueue;
use glimmer_core::RescoreNotifier;

use glimmer_neural::{CharScorer, NeuralError};

mod load_monitor;

pub(super) use load_monitor::ModelLoadMonitor;

use super::*;

impl Host {
    /// 在后台线程加载模型并预热（第一次前向要编译 Metal 内核，几百毫秒），加载完由 [`Self::attach_loaded_model`] 接上。
    /// 没有模型文件就什么都不做。
    pub(super) fn load_local_model(&mut self) {
        if self.model_loader.is_some() || self.engine.has_sentence_scorer() {
            return;
        }
        let candidates = paths::model_candidates();
        if candidates.is_empty() {
            tracing::info!("没有本地整句模型文件，不重排");
            return;
        }
        let (tx, rx) = channel::<Result<CharScorer, NeuralError>>();
        let spawned = std::thread::Builder::new()
            .name("glimmer-model-load".to_owned())
            .spawn(move || {
                let started = std::time::Instant::now();
                // 用户目录的模型加载不了（版本不认、文件坏了）就退回随包那份
                let loaded = CharScorer::load_first(&candidates).and_then(|scorer| {
                    scorer.score("", &["的"])?;
                    Ok(scorer)
                });
                if loaded.is_ok() {
                    tracing::info!(
                        total_ms = started.elapsed().as_millis(),
                        "本地整句模型已加载并预热"
                    );
                }
                let _ = tx.send(loaded);
            });
        match spawned {
            Ok(_) => {
                self.model_loader = Some(rx);
                self.model_watch.watch_loading();
            }
            Err(error) => tracing::warn!(%error, "起不了模型加载线程，本地整句模型不用"),
        }
    }

    /// 加载线程有结果了就接到 Engine 上；每次查询和加载定时器都会看一眼，不阻塞。
    pub fn attach_loaded_model(&mut self) {
        let Some(rx) = &self.model_loader else {
            self.model_watch.stop_watching();
            return;
        };
        match rx.try_recv() {
            Ok(Ok(scorer)) => {
                // 通知要先挂：打分线程起来时把它带走
                self.engine
                    .set_rescoring_notifier(Some(rescoring_notifier()));
                self.engine
                    .set_async_sentence_scorer(Some(Box::new(scorer)));
                self.model_loader = None;
                self.model_watch.stop_watching();
                // 模型上线了：日志里补一条会话信息，之后的条目知道重排开着
                let version = self.version.clone();
                self.engine.log_session(&version, "macos");
                self.rescore_current_round();
            }
            Ok(Err(error)) => {
                tracing::warn!(%error, "本地整句模型加载失败，不重排");
                self.model_loader = None;
                self.model_watch.stop_watching();
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.model_loader = None;
                self.model_watch.stop_watching();
            }
        }
    }

    /// 模型接上时用户正在组句：这一轮的查询从没见过打分器，不补查一次就永远错过重排。
    /// 补查只为攒下整句路径并送去打分，不动画面；用户已翻页或动过高亮就不打扰。
    fn rescore_current_round(&mut self) {
        if self.engine.composition().is_empty()
            || self.translation.is_some()
            || self.session.page != 0
            || self.session.navigated
        {
            return;
        }
        if self.engine.query().is_ok() {
            tracing::info!("模型接上时正在组句，补一轮重排");
            self.request_rescoring();
        }
    }

    /// 卸掉模型（配置关掉）。
    pub(super) fn unload_local_model(&mut self) {
        self.model_loader = None;
        self.engine.set_async_sentence_scorer(None);
        self.model_watch.stop_watching();
    }

    /// 每次查询之后：有整句路径等着打分就立刻送去后台，不等用户停键。
    /// 后台线程排队时只算最新的一批（旧的对应已经过去的输入），连着敲也不会积压；算完由 [`rescoring_notifier`] 叫回主线程。
    pub fn request_rescoring(&mut self) {
        if self.engine.rescoring_pending() {
            self.engine.request_rescoring();
        }
    }

    /// 后台打完一批分：收进缓存，重查一次，候选顺序真变了才重画当前页；用户已翻页或动过高亮就只留着分不动画面。
    pub fn receive_rescoring(&mut self) {
        if !self.engine.poll_rescoring() {
            return;
        }
        if self.engine.composition().is_empty()
            || self.translation.is_some()
            || self.session.page != 0
            || self.session.navigated
        {
            return;
        }
        let Ok(mut query) = self.engine.query() else {
            return;
        };
        // 回来的可能是前几键的分（这一键的还在算）：顺序没变就不重画，免得白闪一次
        let unchanged = {
            let shown = self.session.layout.local();
            shown.len() == query.candidates.items.len()
                && shown
                    .iter()
                    .zip(&query.candidates.items)
                    .all(|(a, b)| a.text == b.text && a.kind == b.kind)
        };
        if !unchanged {
            self.engine.annotate(&mut query.candidates);
            let preedit = Preedit::from_marked(&query.marked_segments(), query.marked_cursor());
            let cloud = self.session.layout.cloud().to_vec();
            self.reset_session(preedit, query.candidates.items);
            if !cloud.is_empty() {
                self.session.layout.set_cloud(cloud);
            }
            self.render();
        }
        // 第二轮：重查时拼出了新路径（各处赢的替换合在一起），它的分还没有，接着要；没有要补的就是这一键定稿了
        if self.engine.rescoring_pending() {
            self.engine.request_rescoring();
        } else {
            self.latency.rescored();
        }
    }
}

/// 打分线程用的通知：把「收分」排到主队列。主队列的块在 run loop 的各个常用模式下都会跑，比 20 毫秒轮询早到、平时不占 CPU。
fn rescoring_notifier() -> RescoreNotifier {
    Arc::new(|| {
        DispatchQueue::main().exec_async(|| {
            // 这一块是 libdispatch 直接调的，panic 同样不能穿出去
            let _ = crate::imk::catch_panic("重排回调", || {
                crate::host::with(Host::receive_rescoring);
            });
        });
    })
}
