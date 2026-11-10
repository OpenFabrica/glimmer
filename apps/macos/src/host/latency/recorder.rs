//! 按键延迟的累计与汇报。

use std::time::{Duration, Instant};

use objc2_foundation::NSProcessInfo;

use super::Stage;
use super::length_bucket::LengthBucket;

/// 多久汇报一次。
const REPORT_INTERVAL: Duration = Duration::from_secs(60);

/// 一键的查询超过这么久就单独记一行分解：分布只说得出「有慢键」，说不出慢在切分、查词、排序还是标注。
const SLOW_QUERY: Duration = Duration::from_millis(8);

/// 两次汇报之间最多单独记多少个慢键：真出了问题时每键都慢，别把日志刷满。
const MAX_SLOW_REPORTS: usize = 12;

/// 每段最多留多少个样本：一分钟敲不到这么多键，超了说明汇报停了，丢掉新的。
const MAX_SAMPLES: usize = 4096;

pub struct LatencyRecorder {
    /// 各段的样本（微秒），下标是 [`Stage::index`]。
    samples: [Vec<u32>; Stage::ALL.len()],

    /// 查询耗时再按缓冲区长度分桶（微秒），下标是 [`LengthBucket::index`]：p95 高时看得出慢在首键还是长串。
    query_by_length: [Vec<u32>; LengthBucket::ALL.len()],

    /// 这一键查询时缓冲区的长度落在哪个桶；没查询过的键为 `None`。
    length: Option<LengthBucket>,

    /// 正在处理的这一键：系统发出事件的时刻（换算到本进程的单调钟）。
    key_at: Option<Instant>,

    /// 这一键里各段的累计（一键里同一段可能跑几次，例如读应用），收尾时各记一个样本。
    pending: [Duration; Stage::ALL.len()],

    /// 这一键重画过候选（没重画的键不算首帧，例如直通给应用的键）。
    refreshed: bool,

    /// 最近一次重画候选的那一键的时刻：重排帧到了从它算起，算过就清。
    awaiting_rescore: Option<Instant>,

    /// 上次汇报以来单独记过几个慢键（见 [`MAX_SLOW_REPORTS`]）。
    slow_reports: usize,

    /// 上次汇报的时间。
    reported_at: Instant,
}

impl Default for LatencyRecorder {
    fn default() -> Self {
        Self {
            samples: Default::default(),
            query_by_length: Default::default(),
            length: None,
            key_at: None,
            pending: Default::default(),
            refreshed: false,
            awaiting_rescore: None,
            slow_reports: 0,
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
        self.length = None;
    }

    /// 这一键要查询了，缓冲区有 `letters` 个字符。只记长度不记内容。
    pub fn note_input_length(&mut self, letters: usize) {
        if self.key_at.is_some() {
            self.length = Some(LengthBucket::of(letters));
        }
    }

    /// 这一键里某一段又花了 `elapsed`。不在按键里（定时器路径）时不记。
    pub fn add(&mut self, stage: Stage, elapsed: Duration) {
        if self.key_at.is_some() {
            self.pending[stage.index()] += elapsed;
        }
    }

    /// 这一键的查询做完了：整段超过 [`SLOW_QUERY`] 就记一行分解。`engine` 是 Engine 自己量的三段（切分含纠错、查词、排序含整句），
    /// `annotate` 是标注译文，`whole` 是壳里「查询」那一段的全部（还含收神经分、给上文、重置会话），差值记成其余。
    /// 只记字母数与耗时，不记敲了什么。
    pub fn note_query(
        &mut self,
        letters: usize,
        engine: glimmer_core::Timings,
        annotate: Duration,
        whole: Duration,
    ) {
        if self.key_at.is_none() || whole < SLOW_QUERY || self.slow_reports >= MAX_SLOW_REPORTS {
            return;
        }
        self.slow_reports += 1;
        let millis = |d: Duration| format!("{:.1}", d.as_secs_f64() * 1000.0);
        let rest = whole.saturating_sub(engine.total() + annotate);
        tracing::info!(
            letters,
            parse = %millis(engine.parse),
            lookup = %millis(engine.lookup),
            rank = %millis(engine.rank),
            annotate = %millis(annotate),
            rest = %millis(rest),
            total = %millis(whole),
            "慢查询（毫秒）"
        );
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
        if let Some(bucket) = self.length.take() {
            let samples = &mut self.query_by_length[bucket.index()];
            if samples.len() < MAX_SAMPLES {
                samples.push(micros(self.pending[Stage::Query.index()]));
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
        self.slow_reports = 0;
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
        // 查询那一段按缓冲区长度再拆一遍，每桶带样本数：桶里只有两三个键时 p95 没有意义
        let by_length: Vec<String> = LengthBucket::ALL
            .into_iter()
            .filter_map(|bucket| {
                let samples = &mut self.query_by_length[bucket.index()];
                let count = samples.len();
                let line = summarize(samples).map(|s| format!("{} {s}×{count}", bucket.label()));
                samples.clear();
                line
            })
            .collect();
        tracing::info!(
            keys,
            "按键延迟（毫秒 p50/p95/最慢）：{}；查询按字母数：{}",
            summary.join("，"),
            by_length.join("，")
        );
    }

    fn push(&mut self, stage: Stage, elapsed: Duration) {
        let samples = &mut self.samples[stage.index()];
        if samples.len() < MAX_SAMPLES {
            samples.push(micros(elapsed));
        }
    }
}

/// 耗时换成微秒样本，超出 `u32`（一个多小时）的按上限记。
fn micros(elapsed: Duration) -> u32 {
    u32::try_from(elapsed.as_micros()).unwrap_or(u32::MAX)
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

    #[test]
    fn query_time_lands_in_the_bucket_of_the_buffer_length() {
        let mut recorder = LatencyRecorder::default();
        let now = NSProcessInfo::processInfo().systemUptime();
        for (letters, millis) in [(1, 6), (5, 2), (24, 3), (25, 12), (60, 15)] {
            recorder.begin_key(now);
            recorder.note_input_length(letters);
            recorder.add(Stage::Query, Duration::from_millis(millis));
            recorder.mark_refreshed();
            recorder.end_key();
        }
        let by = |recorder: &LatencyRecorder, bucket: LengthBucket| {
            recorder.query_by_length[bucket.index()].clone()
        };
        assert_eq!(by(&recorder, LengthBucket::First), vec![6000]);
        assert_eq!(by(&recorder, LengthBucket::Short), vec![2000]);
        assert_eq!(by(&recorder, LengthBucket::Sentence), vec![3000]);
        assert_eq!(by(&recorder, LengthBucket::Long), vec![12000, 15000]);
        // 长度是上一键留下的不能算到下一键头上：没查询的键不进桶
        recorder.begin_key(now);
        recorder.mark_refreshed();
        recorder.end_key();
        assert_eq!(by(&recorder, LengthBucket::Long).len(), 2);
        // 不在按键里（定时器路径）报的长度不记
        recorder.note_input_length(3);
        assert_eq!(recorder.length, None);
    }
}
