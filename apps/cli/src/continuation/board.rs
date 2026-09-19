use super::outcome::Outcome;
use super::point::Point;
use super::tally::Tally;

/// 按上文汉字数分的桶：标签与下界（含），从小到大。
const LENGTH_BUCKETS: [(&str, usize); 3] = [
    ("上文 8–15 字", 8),
    ("上文 16–31 字", 16),
    ("上文 32–64 字", 32),
];

/// 单独列出来的应用数，其余并成「其他应用」。
const TOP_APPS: usize = 5;

/// 一种续写办法的成绩：总数，加上按上文长度、按应用分的桶。
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Board {
    /// 办法的名字。
    pub name: String,

    /// 全部预测点。
    pub overall: Tally,

    /// 按上文长度分桶（标签, 计数）。
    pub by_length: Vec<(String, Tally)>,

    /// 按应用分桶（应用标识, 计数），点数多的在前，最后一个是「其他应用」。
    pub by_app: Vec<(String, Tally)>,
}

impl Board {
    /// 把一种办法在各预测点上的结果汇成一张表；`points` 与 `outcomes` 一一对应。
    pub fn build(name: &str, points: &[Point], outcomes: &[Outcome]) -> Self {
        let mut board = Self {
            name: name.to_owned(),
            by_length: LENGTH_BUCKETS
                .iter()
                .map(|(label, _)| ((*label).to_owned(), Tally::default()))
                .collect(),
            ..Self::default()
        };
        let mut apps: Vec<(String, Tally)> = Vec::new();
        for (point, &outcome) in points.iter().zip(outcomes) {
            board.overall.add(outcome);
            // 下界不超过这个点汉字数的最后一个桶
            if let Some(bucket) = LENGTH_BUCKETS
                .iter()
                .rposition(|&(_, low)| point.han >= low)
            {
                board.by_length[bucket].1.add(outcome);
            }
            let app = point.app.as_deref().unwrap_or("（未知应用）");
            match apps.iter_mut().find(|(name, _)| name == app) {
                Some((_, tally)) => tally.add(outcome),
                None => {
                    let mut tally = Tally::default();
                    tally.add(outcome);
                    apps.push((app.to_owned(), tally));
                }
            }
        }
        apps.sort_by(|a, b| b.1.points.cmp(&a.1.points).then_with(|| a.0.cmp(&b.0)));
        let rest = apps.split_off(apps.len().min(TOP_APPS));
        if !rest.is_empty() {
            let mut other = Tally::default();
            for (_, tally) in &rest {
                other.points += tally.points;
                other.shown += tally.shown;
                other.first += tally.first;
                other.top3 += tally.top3;
                other.prefix_chars += tally.prefix_chars;
            }
            apps.push((format!("其他应用（{} 个）", rest.len()), other));
        }
        board.by_app = apps;
        board
    }
}
