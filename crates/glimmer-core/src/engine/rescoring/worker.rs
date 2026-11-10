use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;

use crate::sentence::SentenceScorer;

/// 一次打分任务：前文与一批文本。
struct Job {
    context: String,
    texts: Vec<String>,
}

/// 后台线程每打完一批分调一次的通知，壳用它把「该收分了」送回自己的事件循环（在打分线程上调，不能碰 Engine）。
pub type RescoreNotifier = Arc<dyn Fn() + Send + Sync>;

/// 打好的分，与任务一一对应。
pub(crate) struct Scored {
    pub context: String,
    pub texts: Vec<String>,
    pub scores: Vec<f64>,
}

/// 后台打分线程：模型前向要几十毫秒，不能放在按键回调里。
/// 任务排队时只算最新的一条（旧的对应已经过去的输入状态）；线程随本结构一起结束。
pub(crate) struct RescoreWorker {
    jobs: Sender<Job>,
    results: Receiver<Scored>,
    handle: Option<JoinHandle<()>>,
}

impl RescoreWorker {
    /// 起打分线程。`notifier` 在每批结果进了结果通道之后调一次，给了它壳就不用轮询。
    pub fn spawn(scorer: Box<dyn SentenceScorer>, notifier: Option<RescoreNotifier>) -> Self {
        let (jobs, job_rx) = channel::<Job>();
        let (result_tx, results) = channel::<Scored>();
        let handle = std::thread::Builder::new()
            .name("glimmer-rescore".to_owned())
            .spawn(move || {
                while let Ok(mut job) = job_rx.recv() {
                    // 攒了好几条只算最后一条
                    while let Ok(newer) = job_rx.try_recv() {
                        job = newer;
                    }
                    let texts: Vec<&str> = job.texts.iter().map(String::as_str).collect();
                    let started = std::time::Instant::now();
                    let scores = scorer.score(&job.context, &texts);
                    tracing::debug!(
                        texts = texts.len(),
                        context_chars = job.context.chars().count(),
                        ms = started.elapsed().as_millis(),
                        "神经重打分完成"
                    );
                    let done = Scored {
                        context: job.context,
                        texts: job.texts,
                        scores,
                    };
                    if result_tx.send(done).is_err() {
                        break;
                    }
                    // 结果已在通道里再通知：壳收到通知时一定取得到
                    if let Some(notifier) = &notifier {
                        notifier();
                    }
                }
            })
            .ok();
        if handle.is_none() {
            tracing::warn!("起不了神经重打分线程，本次不用模型");
        }
        Self {
            jobs,
            results,
            handle,
        }
    }

    pub fn is_alive(&self) -> bool {
        self.handle.is_some()
    }

    pub fn submit(&self, context: String, texts: Vec<String>) {
        if self.jobs.send(Job { context, texts }).is_err() {
            tracing::warn!("神经重打分线程已退出");
        }
    }

    /// 取一条打好的分；没有就 `None`。
    pub fn poll(&self) -> Option<Scored> {
        self.results.try_recv().ok()
    }
}

impl Drop for RescoreWorker {
    fn drop(&mut self) {
        // 关掉任务通道线程就会退出；不等它（模型可能正算到一半）
        let _ = self.handle.take();
    }
}
