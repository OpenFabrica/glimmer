use super::{HIT_CHARS, SUGGESTIONS};

/// 一个预测点上一种办法的结果。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Outcome {
    /// 弹了（至少给了一条）。
    pub shown: bool,

    /// 第一条命中。
    pub first: bool,

    /// 前三条里命中的那条与答案的公共前缀字数（几条都中取最长的）；都不中为 0。
    pub prefix: usize,
}

impl Outcome {
    /// 拿续写与正确答案比。命中 = 公共前缀至少 [`HIT_CHARS`] 个字；只看前 [`SUGGESTIONS`] 条。
    pub fn judge(suggestions: &[String], answer: &str) -> Self {
        let prefixes: Vec<usize> = suggestions
            .iter()
            .take(SUGGESTIONS)
            .map(|text| common_prefix(text, answer))
            .collect();
        let best = prefixes.iter().copied().max().unwrap_or(0);
        Self {
            shown: !prefixes.is_empty(),
            first: prefixes.first().is_some_and(|&n| n >= HIT_CHARS),
            prefix: if best >= HIT_CHARS { best } else { 0 },
        }
    }

    /// 前三条里有命中的。
    pub fn hit(&self) -> bool {
        self.prefix > 0
    }
}

/// 两段文字开头相同的字数。
fn common_prefix(a: &str, b: &str) -> usize {
    a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count()
}
