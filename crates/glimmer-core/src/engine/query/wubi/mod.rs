//! 五笔的候选：全码命中在前、前缀命中作逐键提示，`z` 开头走拼音反查。
//! 按键后要不要自动上屏在 `auto_commit`，连着打编码出整句在 `sentence`。

mod auto_commit;
mod sentence;

use std::cmp::Reverse;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use glimmer_dictionary::{Match, SyllablePattern};

use super::{Query, join_marked};
use crate::candidate::{Candidate, CandidateKind, CandidateList};
use crate::engine::{Engine, Learner, MAX_CANDIDATES, Timings, is_raw};
use crate::parser::ParseError;
use crate::ranking;
use crate::sentence::fallback_log_prob;
use crate::wubi::{REVERSE_LOOKUP_KEY, is_reverse_lookup};

/// 个人词的固定词频仅 100，码表可达数亿。重复选择后最多落后 32 倍，
/// 按同码和全局两份记录累计，连续选 6 次足以超过没有学习记录的首选。
const LEARNED_GAP: f64 = 5.0 * std::f64::consts::LN_2;

/// 一条待排序的码表命中。
struct WubiHit<'a> {
    /// 码表命中。
    hit: Match<'a>,

    /// 编码与作用域整个相同（全码命中），否则是前缀命中（逐键提示）。
    full: bool,

    /// 码表对数概率、通用字频与个人习惯的综合分。
    score: f64,

    /// 在码表返回顺序里的序号（查询时 `enumerate` 记下），平手时按它定序。
    index: usize,
}

impl WubiHit<'_> {
    /// 全码在前，提示短码在前。得分取整后平手保留码表顺序，避免按文本序打乱名次。
    fn key(&self) -> (Reverse<bool>, usize, Reverse<i64>, usize) {
        (
            Reverse(self.full),
            self.hit.pinyin.len(),
            Reverse((self.score * 1000.0).round() as i64),
            self.index,
        )
    }
}

/// 98 等码表用逐行减一的名次作词频。仅校准开头连续、权重差不超过千分之一的同码单字，
/// 遇到词组或缺字频就停，避免把单字提到词组前。基础字频相差百倍最多加 ln(10)。
fn refine_char_order(hits: &mut [WubiHit<'_>], counts: &HashMap<char, u64>) {
    let Some(first) = hits.first() else { return };
    let top = u64::from(first.hit.frequency);
    let frequency = |item: &WubiHit<'_>| {
        let mut chars = item.hit.text.chars();
        let ch = chars.next()?;
        if !item.full
            || chars.next().is_some()
            || u64::from(item.hit.frequency).abs_diff(top) * 1000 > top
        {
            return None;
        }
        counts.get(&ch).copied().filter(|n| *n > 0)
    };
    let Some(min) = hits.iter().map_while(frequency).min() else {
        return;
    };
    for item in hits {
        let Some(count) = frequency(item) else { break };
        item.score += 0.5 * (count as f64 / min as f64).min(100.0).ln();
    }
}

impl Engine {
    /// 五笔查询：直输段原样出；`z` 开头按拼音反查；否则查码表（含用户词），全码命中在前、前缀命中作提示，emoji 按文本照配。
    /// 不做纠错、模糊音、英文混输；整句只在 `[wubi] sentence` 开着时做（[`Self::insert_wubi_sentence`]）。
    pub(super) fn query_wubi(
        &self,
        keys: &str,
        rest: String,
        start: Instant,
    ) -> Result<Query, ParseError> {
        if is_raw(keys, self.modes(), self.shuangpin, self.zhuyin, true) {
            return Ok(self.query_raw(keys, rest, start));
        }
        if keys.starts_with(REVERSE_LOOKUP_KEY) {
            return self.query_reverse_lookup(keys, rest, start);
        }
        let parse = start.elapsed();
        let start = Instant::now();
        let mut items = self.wubi_candidates(keys);
        let lookup = start.elapsed();
        let start = Instant::now();
        // 整句开着：超过四码（或空码）时首选换成整句，拼音行按整句的切法用 `'` 分开
        let typed_display = self.insert_wubi_sentence(keys, &mut items);
        self.insert_wubi_emoji(&mut items);
        Ok(Query {
            segmentations: Vec::new(),
            candidates: CandidateList { items },
            tail: keys.to_owned(),
            text: self.composition.text().to_owned(),
            cursor: self.composition.cursor(),
            rest,
            decoded_keys: false,
            typed_display,
            correction: None,
            timings: Timings {
                parse,
                lookup,
                rank: start.elapsed(),
            },
        })
    }

    /// 拼音反查：`z` 后面的部分当全拼走拼音路径，每个候选右侧注它的五笔码（算不出就不注），上屏吃掉整段作用域。
    /// 只有一个 `z` 时没有候选。
    fn query_reverse_lookup(
        &self,
        keys: &str,
        rest: String,
        start: Instant,
    ) -> Result<Query, ParseError> {
        let Some(scheme) = &self.wubi else {
            return self.query_pinyin(keys, rest, start);
        };
        if !is_reverse_lookup(keys) {
            return Ok(Query {
                tail: keys.to_owned(),
                text: self.composition.text().to_owned(),
                cursor: self.composition.cursor(),
                rest,
                timings: Timings {
                    parse: start.elapsed(),
                    lookup: Duration::ZERO,
                    rank: Duration::ZERO,
                },
                ..Query::default()
            });
        }
        let body = &keys[REVERSE_LOOKUP_KEY.len_utf8()..];
        let mut query = self.query_pinyin(body, rest, start)?;
        for candidate in &mut query.candidates.items {
            match candidate.kind {
                CandidateKind::Chinese | CandidateKind::Sentence | CandidateKind::Cloud => {
                    candidate.reading = scheme.code_of(&candidate.text);
                    candidate.syllables = vec![keys.to_owned()];
                }
                // emoji 按它对应的词消耗拼音，反查里就是整段
                CandidateKind::Emoji => candidate.syllables = vec![keys.to_owned()],
                CandidateKind::English | CandidateKind::Shortcut | CandidateKind::Custom(_) => {}
            }
        }
        // 显示上把 `z` 与切好的拼音连起来：`z'zhong'guo`，光标按字母数对位
        let marked = join_marked(&query.segmentations, &query.tail);
        query.typed_display = Some(format!("{REVERSE_LOOKUP_KEY}'{marked}"));
        Ok(query)
    }

    /// 码表（含用户词）里以 `keys` 为前缀的全部编码，排好序、按文本去重、最多 [`MAX_CANDIDATES`] 条：
    /// 全码命中在前，按码表、通用字频和重复选择加权；作用域不超过 `fixed_order_length` 码时只按码表静态词频
    /// （简码位置固定）；前缀命中短码在前，`hint` 开着时右侧注完整编码。
    pub(in crate::engine) fn wubi_candidates(&self, keys: &str) -> Vec<Candidate> {
        let Some(scheme) = &self.wubi else {
            return Vec::new();
        };
        // 空前缀会匹配整张码表
        if keys.is_empty() {
            return Vec::new();
        }
        let options = scheme.options();
        let fixed = keys.len() <= options.fixed_order_length;
        let dictionaries = self.wubi_dictionaries();
        let total: u64 = dictionaries.iter().map(|d| d.total_frequency()).sum();
        let log_total = (total as f64).max(1.0).ln();
        let pattern = [SyllablePattern::prefix(keys)];
        let position = self.choice_position();
        let mut hits: Vec<WubiHit<'_>> = dictionaries
            .iter()
            .flat_map(|d| d.lookup_pattern(&pattern))
            .enumerate()
            .map(|(index, hit)| {
                let full = hit.pinyin == keys;
                let mut score = fallback_log_prob(hit.frequency, log_total);
                if !full {
                    score += ranking::weight_bonus(self.learner.weight(hit.text));
                }
                WubiHit {
                    hit,
                    full,
                    score,
                    index,
                }
            })
            .collect();
        if !fixed {
            if keys.len() >= 3 {
                refine_char_order(&mut hits, &self.wubi_char_counts);
            }
            let best = hits
                .iter()
                .filter(|item| item.full)
                .map(|item| item.score)
                .fold(f64::NEG_INFINITY, f64::max);
            for item in hits.iter_mut().filter(|item| item.full) {
                // 上屏同时写两份记录，两个计数分别从第二次开始加分。
                let text = item.hit.text;
                let choice = self
                    .learner
                    .choice_weight(keys, text, position)
                    .saturating_sub(1);
                if choice > 0 {
                    item.score = item.score.max(best - LEARNED_GAP)
                        + ranking::choice_bonus(choice, ranking::CHOICE_BONUS, ranking::CHOICE_CAP);
                }
                item.score += ranking::weight_bonus(self.learner.weight(text).saturating_sub(1));
            }
        }
        // 一键前缀能命中上万条：先按键选出够排的量再排，与拼音路径的预选同理（多留一倍给去重）
        let preselect = MAX_CANDIDATES.saturating_mul(2);
        if hits.len() > preselect.saturating_mul(2) {
            hits.select_nth_unstable_by(preselect, |a, b| a.key().cmp(&b.key()));
            hits.truncate(preselect);
        }
        hits.sort_unstable_by_key(|h| h.key());
        let mut seen: std::collections::HashSet<&str> = std::collections::HashSet::new();
        hits.into_iter()
            .filter(|h| seen.insert(h.hit.text))
            .take(MAX_CANDIDATES)
            .map(|h| Candidate {
                text: h.hit.text.to_owned(),
                kind: CandidateKind::Chinese,
                syllables: vec![h.hit.pinyin.to_owned()],
                // 全码是自己敲的，不用看；提示候选注完整编码
                reading: (!h.full && options.hint).then(|| h.hit.pinyin.to_owned()),
                translation: None,
            })
            .collect()
    }
}
