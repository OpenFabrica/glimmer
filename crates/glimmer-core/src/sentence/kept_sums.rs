//! 个人 n-gram 里长行的「折后计数之和」缓存：绝对折扣每次打分都要它，长行现算太贵。

use std::sync::{Mutex, PoisonError};

use foldhash::HashMap;

/// 不到这么多条的行直接现算：几十次加法比查缓存还便宜。
const MIN_CACHED_ROW: usize = 32;

/// 一行后词表的 `Σ max(次数 − D, 0)`，按行缓存。
///
/// 句首那一行（前词是句首标记）会随使用长到上万条，而一键里有几百个候选各要算一次：
/// 现算是每键几百万次加法（2026-11-10 实测 1.4 万条的句首行让排序从 3 毫秒涨到 7–17 毫秒），而且越用越慢。
///
/// 键是行的内存地址加折扣值：行只在 [`UserNgram`](super::UserNgram) 被可变借用时才会搬动或改动，
/// 所以每个改计数的入口都要调 [`Self::clear`]；克隆出来的是空缓存（新对象里行的地址不同）。
#[derive(Debug, Default)]
pub(super) struct KeptSums {
    /// (行地址, 折扣的位模式) → 折后计数之和。打分在主线程与评测线程都会发生，所以带锁。
    sums: Mutex<HashMap<(usize, u64), f64>>,
}

impl KeptSums {
    /// `row` 在折扣 `discount` 下的折后计数之和；长行算过一次就记住。
    pub(super) fn of(&self, row: &HashMap<String, u32>, discount: f64) -> f64 {
        if row.len() < MIN_CACHED_ROW {
            return kept_sum(row, discount);
        }
        let key = (std::ptr::from_ref(row) as usize, discount.to_bits());
        // 缓存里只有算出来的数，持锁的线程 panic 了也还是对的
        let mut sums = self.sums.lock().unwrap_or_else(PoisonError::into_inner);
        *sums.entry(key).or_insert_with(|| kept_sum(row, discount))
    }

    /// 计数要变了：全部作废。改动只在上屏、撤销、忘词时发生，比打分少几个数量级，不值得只清一行。
    pub(super) fn clear(&mut self) {
        self.sums
            .get_mut()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }
}

impl Clone for KeptSums {
    /// 克隆不带缓存：键是原对象里行的地址，在新对象里没有意义。
    fn clone(&self) -> Self {
        Self::default()
    }
}

/// 现算一行的折后计数之和。
fn kept_sum(row: &HashMap<String, u32>, discount: f64) -> f64 {
    row.values()
        .map(|count| (f64::from(*count) - discount).max(0.0))
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(entries: usize) -> HashMap<String, u32> {
        (0..entries)
            .map(|i| (format!("词{i}"), (i % 5) as u32 + 1))
            .collect()
    }

    #[test]
    fn cached_sum_equals_a_fresh_one_for_every_discount() {
        let sums = KeptSums::default();
        let long = row(500);
        for discount in [0.0, 0.75, 2.0] {
            let fresh = kept_sum(&long, discount);
            assert_eq!(sums.of(&long, discount), fresh);
            // 第二次走缓存，数不变
            assert_eq!(sums.of(&long, discount), fresh);
        }
        assert_eq!(sums.sums.lock().unwrap().len(), 3);
    }

    #[test]
    fn short_rows_are_not_cached() {
        let sums = KeptSums::default();
        let short = row(MIN_CACHED_ROW - 1);
        assert_eq!(sums.of(&short, 0.75), kept_sum(&short, 0.75));
        assert!(sums.sums.lock().unwrap().is_empty());
    }

    #[test]
    fn clear_and_clone_start_empty() {
        let mut sums = KeptSums::default();
        let long = row(100);
        sums.of(&long, 0.75);
        assert!(sums.clone().sums.lock().unwrap().is_empty());
        sums.clear();
        assert!(sums.sums.lock().unwrap().is_empty());
    }
}
