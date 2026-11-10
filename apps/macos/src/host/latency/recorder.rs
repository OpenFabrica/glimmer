//! 按键延迟的累计与汇报。

use std::time::{Duration, Instant};

use objc2_foundation::NSProcessInfo;

use super::Stage;

/// 多久汇报一次。
const REPORT_INTERVAL: Duration = Duration::from_secs(60);

/// 每段最多留多少个样本：一分钟敲不到这么多键，超了说明汇报停了，丢掉新的。
const MAX_SAMPLES: usize = 4096;

pub struct LatencyRecorder {
    /// 各段的样本（微秒），下标是 [`Stage::index`]。
    samples: [Vec<u32>; Stage::ALL.len()],

    /// 正在处理的这一键：系统发出事件的时刻（换算到本进程的单调钟）。
    key_at: Option<Instant>,

    /// 这一键里各段的累计（一键里同一段可能跑几次，例如读应用），收尾时各记一个样本。
    pending: [Duration; Stage::ALL.len()],

    /// 这一键重画过候选（没重画的键不算首帧，例如直通给应用的键）。
    refreshed: bool,

    /// 最近一次重画候选的那一键的时刻：重排帧到了从它算起，算过就清。
    awaiting_rescore: Option<Instant>,

    /// 上次汇报的时间。
    reported_at: Instant,
}

impl Default for LatencyRecorder {
    fn default() -> Self {
        Self {
            samples: Default::default(),
            key_at: None,
            pending: Default::default(),
            refreshed: false,
            awaiting_rescore: None,
            reported_at: Instant::now(),
        }
    }
}

impl LatencyRecorder {
    /// 一键开始。`event_uptime` 是事件自带的时间戳（开机以来的秒数，`NSEvent.timestamp`）。
    pub fn begin_key(&mut self, event_uptime: f64) {
        let now = Instant::now();
        // 事件时间戳与 systemUptime 同一个钟；差值是送达耗时，异常值（负数、睡眠唤醒后的大数）按 0 算
        let delivery = NSProcessInfo::processInfo().systemUptime() - event_uptime;
        let delivery = if (0.0..5.0).contains(&delivery) {
            Duration::from_secs_f64(delivery)
        } else {
            Duration::ZERO
        };
        self.key_at = Some(now.checked_sub(delivery).unwrap_or(now));
        self.pending = Default::default();
        self.pending[Stage::Delivery.index()] = delivery;
        self.refreshed = false;
    }

    /// 这一键里某一段又花了 `elapsed`。不在按键里（定时器路径）时不记。
    pub fn add(&mut self, stage: Stage, elapsed: Duration) {
        if self.key_at.is_some() {
            self.pending[stage.index()] += elapsed;
        }
    }

    /// 这一键重画了候选。
    pub fn mark_refreshed(&mut self) {
        self.refreshed = self.key_at.is_some();
    }

    /// 一键结束：重画过候选的键各段记一个样本。
    pub fn end_key(&mut self) {
        let Some(key_at) = self.key_at.take() else {
            return;
        };
        if !self.refreshed {
            return;
        }
        self.pending[Stage::FirstFrame.index()] = key_at.elapsed();
        for stage in Stage::ALL {
            if stage != Stage::Rescored {
                let elapsed = self.pending[stage.index()];
                self.push(stage, elapsed);
            }
        }
        self.awaiting_rescore = Some(key_at);
    }

    /// 这一键的神经分全部到齐、候选定稿了。一键只记一次。
    pub fn rescored(&mut self) {
        if let Some(key_at) = self.awaiting_rescore.take() {
            self.push(Stage::Rescored, key_at.elapsed());
        }
    }

    /// 到点就把这段时间的分布写一行日志并清空；没有样本不写。
    pub fn report_if_due(&mut self) {
        if self.reported_at.elapsed() < REPORT_INTERVAL {
            return;
        }
        self.reported_at = Instant::now();
        let keys = self.samples[Stage::FirstFrame.index()].len();
        if keys == 0 {
            return;
        }
        let summary: Vec<String> = Stage::ALL
            .into_iter()
            .filter_map(|stage| {
                let samples = &mut self.samples[stage.index()];
                let line = summarize(samples).map(|s| format!("{} {s}", stage.label()));
                samples.clear();
                line
            })
            .collect();
        tracing::info!(
            keys,
            "按键延迟（毫秒 p50/p95/最慢）：{}",
            summary.join("，")
        );
    }

    fn push(&mut self, stage: Stage, elapsed: Duration) {
        let samples = &mut self.samples[stage.index()];
        if samples.len() < MAX_SAMPLES {
            samples.push(u32::try_from(elapsed.as_micros()).unwrap_or(u32::MAX));
        }
    }
}

/// 一段样本的 `p50/p95/最慢`（毫秒，一位小数）；没有样本返回 `None`。会把样本排序。
fn summarize(samples: &mut [u32]) -> Option<String> {
    if samples.is_empty() {
        return None;
    }
    samples.sort_unstable();
    let at = |fraction: f64| {
        let index = ((samples.len() - 1) as f64 * fraction).round() as usize;
        f64::from(samples[index]) / 1000.0
    };
    Some(format!("{:.1}/{:.1}/{:.1}", at(0.5), at(0.95), at(1.0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summarize_reports_median_p95_and_max() {
        let mut samples: Vec<u32> = (1..=100).map(|ms| ms * 1000).collect();
        assert_eq!(summarize(&mut samples).as_deref(), Some("51.0/95.0/100.0"));
        assert_eq!(summarize(&mut []), None);
    }

    #[test]
    fn keys_without_refresh_are_not_sampled() {
        let mut recorder = LatencyRecorder::default();
        let now = NSProcessInfo::processInfo().systemUptime();
        recorder.begin_key(now);
        recorder.add(Stage::Query, Duration::from_millis(2));
        recorder.end_key();
        assert!(recorder.samples[Stage::FirstFrame.index()].is_empty());
        recorder.begin_key(now);
        recorder.add(Stage::Query, Duration::from_millis(2));
        recorder.add(Stage::Query, Duration::from_millis(3));
        recorder.mark_refreshed();
        recorder.end_key();
        assert_eq!(recorder.samples[Stage::Query.index()], vec![5000]);
        assert_eq!(recorder.samples[Stage::FirstFrame.index()].len(), 1);
        recorder.rescored();
        recorder.rescored();
        assert_eq!(recorder.samples[Stage::Rescored.index()].len(), 1);
    }
}
