//! 请求额度的句柄：联想线程、释义兜底线程与壳的界面共用一份账本。

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use super::ledger::{Ledger, read_months};

/// 云端请求的额度：每分钟最多发几个（`[predict] max_per_minute`），本月已经发了几个。
/// 克隆出来的句柄指向同一份账本；每放行一个请求就把月度计数落一次盘。
#[derive(Clone)]
pub struct RequestQuota {
    /// 账本。发请求的两个后台线程与读用量的界面线程都要碰，所以带锁。
    ledger: Arc<Mutex<Ledger>>,
}

impl RequestQuota {
    /// 月度计数记在 `path`（壳给用户数据目录下的 `cloud-usage.tsv`），已有的先读进来。
    pub fn open(path: PathBuf) -> Self {
        Self::with_ledger(Ledger::open(Some(path)))
    }

    /// 只在内存里记、不落盘：CLI、测试、「测试连接」用。
    pub fn in_memory() -> Self {
        Self::with_ledger(Ledger::open(None))
    }

    fn with_ledger(ledger: Ledger) -> Self {
        Self {
            ledger: Arc::new(Mutex::new(ledger)),
        }
    }

    /// 换每分钟上限，0 是不限。配置变了重建联想器时跟着调。
    pub fn set_limit(&self, per_minute: u32) {
        self.lock().set_limit(per_minute);
    }

    /// 当前的每分钟上限，0 是不限。
    pub fn limit(&self) -> u32 {
        self.lock().limit()
    }

    /// 要发一个请求：放行返回 `true` 并记进本月计数，这一分钟到了上限返回 `false`。
    pub(crate) fn admit(&self) -> bool {
        let mut ledger = self.lock();
        if !ledger.admit(Instant::now(), &current_month()) {
            return false;
        }
        // 每个请求落一次盘：文件只有几行，写在后台线程里，换来进程被杀也不丢计数
        if let Err(error) = ledger.save() {
            tracing::warn!(%error, "云端请求计数保存失败");
        }
        true
    }

    /// 本月已经发出去的请求数。
    pub fn this_month(&self) -> u64 {
        self.lock().count(&current_month())
    }

    /// 不开账本，直接读 `path` 里本月的请求数：另一个进程（Windows 设置程序）看用量用。
    pub fn read_this_month(path: &Path) -> u64 {
        read_months(path)
            .get(&current_month())
            .copied()
            .unwrap_or(0)
    }

    /// 账本里只有计数，持锁的线程 panic 了数据也还是完整的，照常用。
    fn lock(&self) -> MutexGuard<'_, Ledger> {
        self.ledger.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// 本机时区的当前月份，写成 `2026-11`。
fn current_month() -> String {
    let today = jiff::Zoned::now().date();
    format!("{:04}-{:02}", today.year(), today.month())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clones_share_one_ledger() {
        let quota = RequestQuota::in_memory();
        let other = quota.clone();
        other.set_limit(1);
        assert_eq!(quota.limit(), 1);
        assert!(quota.admit());
        assert!(!other.admit());
        assert_eq!(other.this_month(), 1);
    }

    #[test]
    fn another_process_reads_what_was_admitted() {
        let dir = std::env::temp_dir().join(format!("glimmer-quota-read-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("cloud-usage.tsv");
        assert_eq!(RequestQuota::read_this_month(&path), 0);
        let quota = RequestQuota::open(path.clone());
        assert!(quota.admit());
        assert!(quota.admit());
        assert_eq!(RequestQuota::read_this_month(&path), 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
