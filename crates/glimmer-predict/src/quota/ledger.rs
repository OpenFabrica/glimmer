//! 请求账本：最近一分钟发了几个（限流用）、每个月发了几个（给用户看用量）。

use std::collections::{BTreeMap, VecDeque};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use glimmer_core::storage::{read_text_lossy, write_atomic_str};

/// 限流窗口：一分钟。
const WINDOW: Duration = Duration::from_secs(60);

/// [`RequestQuota`](super::RequestQuota) 锁里的状态。时间与月份都由调用方给，测试里好造。
pub(super) struct Ledger {
    /// 落盘位置；`None` 只在内存里记（CLI、测试、测试连接）。
    path: Option<PathBuf>,

    /// 每分钟最多发几个请求，0 是不限。
    limit: u32,

    /// 最近一分钟内放行的请求各在什么时候，旧的在前。
    recent: VecDeque<Instant>,

    /// 月份（`2026-11`）→ 那个月放行的请求数。
    months: BTreeMap<String, u64>,
}

impl Ledger {
    /// 读 `path` 里已有的月度计数；文件不存在或读不了都从空的起，坏行跳过。
    pub(super) fn open(path: Option<PathBuf>) -> Self {
        let months = path.as_deref().map(read_months).unwrap_or_default();
        Self {
            path,
            limit: 0,
            recent: VecDeque::new(),
            months,
        }
    }

    pub(super) fn set_limit(&mut self, limit: u32) {
        self.limit = limit;
    }

    pub(super) fn limit(&self) -> u32 {
        self.limit
    }

    /// 要发一个请求：这一分钟还没到上限就放行并记一笔，到了返回 `false`（调用方不发）。
    pub(super) fn admit(&mut self, now: Instant, month: &str) -> bool {
        // 滑动窗口：先丢掉一分钟以前的，剩下的就是这一分钟已经发的
        while self
            .recent
            .front()
            .is_some_and(|sent| now.duration_since(*sent) >= WINDOW)
        {
            self.recent.pop_front();
        }
        if self.limit != 0 && self.recent.len() >= self.limit as usize {
            return false;
        }
        self.recent.push_back(now);
        *self.months.entry(month.to_owned()).or_default() += 1;
        true
    }

    pub(super) fn count(&self, month: &str) -> u64 {
        self.months.get(month).copied().unwrap_or(0)
    }

    /// 把月度计数原子地写回去；只在内存里记的什么都不做。
    pub(super) fn save(&self) -> io::Result<()> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        let mut text = String::new();
        for (month, count) in &self.months {
            text.push_str(&format!("{month}\t{count}\n"));
        }
        write_atomic_str(path, &text)
    }
}

/// 读月度计数文件：一行 `月份<TAB>次数`。
pub(super) fn read_months(path: &Path) -> BTreeMap<String, u64> {
    let text = match read_text_lossy(path) {
        Ok(Some(text)) => text,
        Ok(None) => return BTreeMap::new(),
        Err(error) => {
            tracing::warn!(path = %path.display(), %error, "云端请求计数读不了，从零记起");
            return BTreeMap::new();
        }
    };
    text.lines()
        .filter_map(|line| {
            let (month, count) = line.split_once('\t')?;
            Some((month.trim().to_owned(), count.trim().parse().ok()?))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limit_holds_within_a_minute_and_frees_up_after() {
        let mut ledger = Ledger::open(None);
        ledger.set_limit(2);
        let start = Instant::now();
        assert!(ledger.admit(start, "2026-11"));
        assert!(ledger.admit(start + Duration::from_secs(10), "2026-11"));
        assert!(!ledger.admit(start + Duration::from_secs(20), "2026-11"));
        // 被挡的不记数
        assert_eq!(ledger.count("2026-11"), 2);
        // 第一个请求满一分钟后腾出一个位置
        assert!(ledger.admit(start + Duration::from_secs(60), "2026-11"));
        assert!(!ledger.admit(start + Duration::from_secs(61), "2026-11"));
        assert_eq!(ledger.count("2026-11"), 3);
    }

    #[test]
    fn zero_limit_means_unlimited() {
        let mut ledger = Ledger::open(None);
        let now = Instant::now();
        for _ in 0..500 {
            assert!(ledger.admit(now, "2026-11"));
        }
        assert_eq!(ledger.count("2026-11"), 500);
    }

    #[test]
    fn months_are_counted_apart_and_survive_a_reopen() {
        let dir = std::env::temp_dir().join(format!("glimmer-quota-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("cloud-usage.tsv");
        let mut ledger = Ledger::open(Some(path.clone()));
        let now = Instant::now();
        ledger.admit(now, "2026-10");
        ledger.admit(now, "2026-11");
        ledger.admit(now, "2026-11");
        ledger.save().unwrap();

        let reopened = Ledger::open(Some(path.clone()));
        assert_eq!(reopened.count("2026-10"), 1);
        assert_eq!(reopened.count("2026-11"), 2);
        assert_eq!(reopened.count("2026-12"), 0);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn broken_lines_are_skipped() {
        let dir = std::env::temp_dir().join(format!("glimmer-quota-bad-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("cloud-usage.tsv");
        std::fs::write(&path, "2026-10\t7\n乱码\n2026-11\tabc\n2026-12\t3\n").unwrap();
        let months = read_months(&path);
        assert_eq!(months.len(), 2);
        assert_eq!(months["2026-10"], 7);
        assert_eq!(months["2026-12"], 3);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
