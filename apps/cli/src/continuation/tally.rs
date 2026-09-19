use super::outcome::Outcome;

/// 一组预测点上的计数。
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Tally {
    /// 预测点数。
    pub points: usize,

    /// 弹了的点数。
    pub shown: usize,

    /// 第一条命中的点数。
    pub first: usize,

    /// 前三条有命中的点数。
    pub top3: usize,

    /// 命中的那些点上公共前缀字数之和。
    pub prefix_chars: usize,
}

impl Tally {
    /// 记一个点。
    pub fn add(&mut self, outcome: Outcome) {
        self.points += 1;
        self.shown += usize::from(outcome.shown);
        self.first += usize::from(outcome.first);
        self.top3 += usize::from(outcome.hit());
        self.prefix_chars += outcome.prefix;
    }

    /// 弹了但三条都不中的点数。
    pub fn disturbed(&self) -> usize {
        self.shown - self.top3
    }

    /// 前三条命中率（占全部预测点）。
    pub fn top3_rate(&self) -> f64 {
        ratio(self.top3, self.points)
    }

    /// 打扰率：弹了但三条都不中的点占全部预测点的比例。
    pub fn disturb_rate(&self) -> f64 {
        ratio(self.disturbed(), self.points)
    }
}

/// `part / whole`；分母为 0 时是 0。
pub fn ratio(part: usize, whole: usize) -> f64 {
    if whole == 0 {
        0.0
    } else {
        part as f64 / whole as f64
    }
}
