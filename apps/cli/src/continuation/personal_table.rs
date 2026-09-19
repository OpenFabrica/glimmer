use std::collections::HashMap;

use super::segment::Segment;

/// 三元上文见过时它占的权重，其余给二元。
const TRIPLE_WEIGHT: f64 = 0.6;

/// 评测用的个人 n-gram：以「一次上屏」为词，记二元与三元计数。
///
/// 与输入法里的 `UserNgram` 同一个思路（上屏的词序列，直通字符与段落边界断链），但不是同一张表：
/// 日志里整句上屏只有整句文字、没有当时的分词，所以这里整句算一个词；也不做「超过上限减半」的衰减。
#[derive(Debug, Default)]
pub struct PersonalTable {
    /// 前词 → (后词 → 次数)。
    pairs: HashMap<String, HashMap<String, u32>>,

    /// (前二词, 前词) → (后词 → 次数)。
    triples: HashMap<(String, String), HashMap<String, u32>>,
}

impl PersonalTable {
    /// 学一段里 `days` 这些天的上屏；直通字符断链，不在这些天里的上屏也断链。
    pub fn learn(&mut self, segment: &Segment, days: &[String]) {
        let mut earlier: Option<&str> = None;
        let mut previous: Option<&str> = None;
        for piece in &segment.pieces {
            if !piece.commit || !days.contains(&piece.day) {
                earlier = None;
                previous = None;
                continue;
            }
            if let Some(previous) = previous {
                *self
                    .pairs
                    .entry(previous.to_owned())
                    .or_default()
                    .entry(piece.text.clone())
                    .or_default() += 1;
                if let Some(earlier) = earlier {
                    *self
                        .triples
                        .entry((earlier.to_owned(), previous.to_owned()))
                        .or_default()
                        .entry(piece.text.clone())
                        .or_default() += 1;
                }
            }
            earlier = previous;
            previous = Some(&piece.text);
        }
    }

    /// 不同的 (前词, 后词) 对数。
    pub fn pair_count(&self) -> usize {
        self.pairs.values().map(HashMap::len).sum()
    }

    /// 跟在 `earlier previous` 后面的词与条件概率，连同这个上文一共见过几次（证据量，调用方拿它定个人与静态的权重）。
    /// 三元上文见过就按 [`TRIPLE_WEIGHT`] 与二元插值，没见过只用二元；二元也没见过返回空表与 0。
    pub fn successors(&self, earlier: Option<&str>, previous: &str) -> (Vec<(String, f64)>, u32) {
        let Some(pairs) = self.pairs.get(previous) else {
            return (Vec::new(), 0);
        };
        let pair_total: u32 = pairs.values().sum();
        let triples = earlier
            .and_then(|earlier| self.triples.get(&(earlier.to_owned(), previous.to_owned())));
        let triple_total: u32 = triples.map_or(0, |next| next.values().sum());
        let found = pairs
            .iter()
            .map(|(word, &count)| {
                let pair = f64::from(count) / f64::from(pair_total);
                let probability = match triples {
                    Some(next) => {
                        let triple = f64::from(next.get(word).copied().unwrap_or(0))
                            / f64::from(triple_total);
                        TRIPLE_WEIGHT * triple + (1.0 - TRIPLE_WEIGHT) * pair
                    }
                    None => pair,
                };
                (word.clone(), probability)
            })
            .collect();
        (found, pair_total)
    }
}
