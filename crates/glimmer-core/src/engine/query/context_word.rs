//! 完整词候选采用同一次整句神经重排的胜出结果；没有上文时保留词级顺序。

use crate::candidate::{Candidate, CandidateKind};
use crate::engine::{Engine, Learner};
use crate::sentence::Conversion;

impl Engine {
    /// 整句重排的胜出结果正好是一个已有的完整词时，把它提到同读音完整词的最前面。
    pub(super) fn promote_contextual_word(&self, items: &mut Vec<Candidate>, best: &Conversion) {
        let input = self.composition.scope();
        if !self.has_sentence_scorer()
            || !self.last_rescored.get()
            || self.shuangpin.is_some()
            || self.zhuyin
            || self.wubi.is_some()
            || best.altered()
            || best.syllables.concat() != input
        {
            return;
        }
        let context = self.rescoring_context();
        if context.is_empty() {
            return;
        }
        let matching = |candidate: &Candidate| {
            candidate.kind == CandidateKind::Chinese && candidate.syllables == best.syllables
        };
        let Some(first) = items.iter().position(matching) else {
            return;
        };
        let Some(winner) = items
            .iter()
            .position(|c| matching(c) && c.text == best.text)
        else {
            return;
        };
        // 用户在这串字母下亲手选过排在前面的那个词就不动它。按总次数看，不分句首句中：
        // 次数是按位置分桶记的，可模型并不知道用户纠正过它，只查当前这一桶的话，换个位置同一个错又回来了
        // （`denglu` 在句首选过 登录，句中仍被 登陆 顶掉）
        if winner <= first || self.learner.choice_total(input, &items[first].text) > 0 {
            return;
        }
        // 异步首帧先保留静态顺序，两个完整词都已在当前上文打过分后再采用胜出结果。
        let cache = self.neural_cache.borrow();
        if cache.context() != context
            || cache.get(&items[first].text).is_none()
            || cache.get(&items[winner].text).is_none()
        {
            return;
        }
        let candidate = items.remove(winner);
        items.insert(first, candidate);
    }

    /// 单音节输入（`ta` / `shui`）没有整句路径可排：把排在最前的几个同音字交给模型，按上文挑一个提到最前。
    ///
    /// 只在模型的分领先现在的第一个至少 [`Engine::set_neural_single_margin`] 给的门槛时才换；用户在这个音节下亲手选过
    /// 第一个字就不动（与 [`Self::promote_contextual_word`] 同一条保护）。异步打分时缺的分先记下、这一帧不动。
    pub(super) fn promote_contextual_single(&self, items: &mut Vec<Candidate>) {
        let Some(margin) = self.neural_single_margin else {
            return;
        };
        let input = self.composition.scope();
        if !self.has_sentence_scorer()
            || self.shuangpin.is_some()
            || self.zhuyin
            || self.wubi.is_some()
        {
            return;
        }
        let context = self.rescoring_context();
        if context.is_empty() {
            return;
        }
        // 只看排在最前的一小段里、读音正好是这个音节的单字：再往后的字静态分差得远，模型不该一步翻上来
        let rivals: Vec<usize> = items
            .iter()
            .take(SINGLE_SCAN)
            .enumerate()
            .filter(|(_, c)| {
                c.kind == CandidateKind::Chinese
                    && c.syllables.len() == 1
                    && c.syllables[0] == input
                    && c.text.chars().count() == 1
            })
            .map(|(index, _)| index)
            .take(SINGLE_RIVALS)
            .collect();
        let Some(&first) = rivals.first() else {
            return;
        };
        if rivals.len() < 2 || self.learner.choice_total(input, &items[first].text) > 0 {
            return;
        }
        let mut cache = self.neural_cache.borrow_mut();
        cache.ensure_context(&context);
        let missing: Vec<&str> = rivals
            .iter()
            .map(|&index| items[index].text.as_str())
            .filter(|text| cache.get(text).is_none())
            .collect();
        if !missing.is_empty() {
            match &self.sentence_scorer {
                Some(scorer) => {
                    let scores = scorer.score(&context, &missing);
                    if scores.len() != missing.len() {
                        return;
                    }
                    for (text, score) in missing.iter().zip(scores) {
                        cache.insert(text, score);
                    }
                }
                None => {
                    for text in missing {
                        cache.want(text);
                    }
                    return;
                }
            }
        }
        let score = |index: usize| cache.get(&items[index].text).unwrap_or(f64::NEG_INFINITY);
        let winner = rivals
            .iter()
            .copied()
            .max_by(|a, b| {
                score(*a)
                    .partial_cmp(&score(*b))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .unwrap_or(first);
        let promote = winner != first && score(winner) - score(first) >= margin;
        drop(cache);
        self.last_rescored.set(true);
        if promote {
            let candidate = items.remove(winner);
            items.insert(first, candidate);
        }
    }
}

/// 单音节重排只在前这么多个候选里找同音字。
const SINGLE_SCAN: usize = 9;

/// 单音节重排最多比几个同音字。
const SINGLE_RIVALS: usize = 5;
