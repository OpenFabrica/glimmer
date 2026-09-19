use std::collections::HashMap;

use glimmer_core::sentence::LanguageModel;
use glimmer_lm::BigramModel;

use super::continuer::Continuer;
use super::personal_table::PersonalTable;
use super::point::Point;
use super::{ANSWER_CHARS, SUGGESTIONS};

/// 个人上文见过 n 次时个人表占 n / (n + K)：见得越多越信个人，没见过全靠静态模型。
const PERSONAL_K: f64 = 2.0;

/// 静态模型每一步只看计数最高的这么多个后继。
const STATIC_SUCCESSORS: usize = 20;

/// 找静态模型的前词时，从文字末尾最多往回看几个字。
const MAX_WORD_CHARS: usize = 6;

/// 基线：个人 n-gram + 静态 bigram 贪心续写。第一步取分最高的几个词各开一条，之后每条每步只接分最高的词。
pub struct NgramContinuer {
    /// 学习天里学到的个人表。
    personal: PersonalTable,

    /// 静态词级 bigram；没有产品数据时为 `None`，只剩个人表。
    model: Option<BigramModel>,
}

impl NgramContinuer {
    pub fn new(personal: PersonalTable, model: Option<BigramModel>) -> Self {
        Self { personal, model }
    }

    /// `text` 末尾最长的、静态模型认识的词（整句上屏没有分词，只能从尾巴上认一个词出来当前词）。
    fn last_static_word<'a>(&self, text: &'a str) -> Option<&'a str> {
        let model = self.model.as_ref()?;
        let starts: Vec<usize> = text.char_indices().map(|(i, _)| i).collect();
        let from = starts.len().saturating_sub(MAX_WORD_CHARS);
        starts[from..]
            .iter()
            .map(|&start| &text[start..])
            .find(|word| model.log_prob(None, word).is_some())
    }

    /// 下一个词的候选与分，从高到低：个人表与静态模型按证据量插值。`text` 是到目前为止的全部文字。
    fn next_words(&self, earlier: Option<&str>, previous: &str, text: &str) -> Vec<(String, f64)> {
        let (personal, seen) = self.personal.successors(earlier, previous);
        let weight = f64::from(seen) / (f64::from(seen) + PERSONAL_K);
        let mut scores: HashMap<String, f64> = personal
            .into_iter()
            .map(|(word, probability)| (word, weight * probability))
            .collect();
        if let (Some(model), Some(last)) = (self.model.as_ref(), self.last_static_word(text)) {
            let mut after: Vec<(&str, u32)> = model.successors(last).collect();
            after.sort_unstable_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
            for (word, _) in after.into_iter().take(STATIC_SUCCESSORS) {
                let probability = model.log_prob(Some(last), word).map_or(0.0, f64::exp);
                *scores.entry(word.to_owned()).or_default() += (1.0 - weight) * probability;
            }
        }
        let mut ranked: Vec<(String, f64)> = scores.into_iter().collect();
        // 分相同时按词排，结果不随哈希表的遍历顺序变
        ranked.sort_unstable_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        ranked
    }
}

impl Continuer for NgramContinuer {
    fn name(&self) -> &str {
        "个人 n-gram + 静态 bigram（贪心）"
    }

    fn suggest(&mut self, point: &Point) -> Vec<String> {
        let first = self.next_words(point.earlier.as_deref(), &point.previous, &point.context);
        first
            .into_iter()
            .take(SUGGESTIONS)
            .map(|(word, _)| {
                // 这一条已经接上的词；上文链从预测点的前词接着走
                let mut words = vec![word];
                let mut line = words[0].clone();
                while line.chars().count() < ANSWER_CHARS {
                    let previous = &words[words.len() - 1];
                    let earlier = match words.len() {
                        1 => Some(point.previous.as_str()),
                        n => Some(words[n - 2].as_str()),
                    };
                    let text = format!("{}{line}", point.context);
                    // 接上去的词与前词一样多半是「的的的」式的死循环，停
                    let Some((next, _)) = self
                        .next_words(earlier, previous, &text)
                        .into_iter()
                        .find(|(next, _)| next != previous)
                    else {
                        break;
                    };
                    line.push_str(&next);
                    words.push(next);
                }
                line.chars().take(ANSWER_CHARS).collect()
            })
            .collect()
    }
}
