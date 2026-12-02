//! 整句候选：整段拼音的转换放在哪一位，什么时候让给整词或补全词，纠错读法胜出时把原样读法留在后面。

use crate::candidate::{Candidate, CandidateKind};
use crate::engine::Engine;
use crate::engine::query::EnglishTail;
use crate::parser::{self, Segmentation};
use crate::sentence::{self, Conversion, LONG_WORD_SYLLABLES, MIN_COMPLETION_CHARS};

/// 整句候选与它该放的位置。
pub(super) struct SentencePlacement {
    /// 整句候选本身（路径靠敲错变体读成一个词时是普通词候选）；最优路径就是词级已有的一个词时没有。
    pub sentence: Option<Candidate>,

    /// 整句排在第一个词后面：那个词是按原样读出的整词，或盖住整段输入的补全词。
    pub yields: bool,

    /// 最优路径不是按敲的原样读的（敲错变体、模糊音、把末尾音节补长）时，按原样读出的整句，紧跟在后面。
    pub as_typed: Option<Candidate>,
}

impl Engine {
    /// 整句候选。没有英文尾段时是整段拼音的转换（[`Self::plain_sentence`]），排在开头的英文候选之后；
    /// 整段按敲的原样正好是一个词、整句领先它不多时再往后一位，排在那个词后面。
    /// 有英文尾段且英文读法胜出（`head_wins`）时，头段的转换加上那个词排第一（`woxiangxuehaorust` → 我想学好rust），
    /// 整段也能读成拼音的再把拼音读法的整句放在第二；英文读法输了就不出（`diaoyong` 不出 掉Yong），
    /// 免得把真正要的候选往后挤。
    /// `typos` 为假时词图里不加敲错边（整段一处编辑的纠错已经生效，不在纠正后的拼音上再猜第二处）。
    pub(super) fn insert_sentence(
        &self,
        items: &mut Vec<Candidate>,
        segmentations: &[Segmentation],
        typos: bool,
        english_tail: Option<&EnglishTail>,
        head_wins: bool,
    ) {
        let Some(best) = segmentations.first() else {
            return;
        };
        let keys = self.composition.scope();
        let first_segmentation = |text: &str| {
            let mut segmentations = parser::segment(text).ok()?;
            self.prefer_convertible(&mut segmentations, typos);
            segmentations.into_iter().next()
        };
        match english_tail {
            Some(tail) if head_wins => {
                if let Some(mixed) = self.mixed_sentence(best, tail, typos) {
                    items.insert(0, mixed);
                }
                if tail.competes
                    && let Some(full) = first_segmentation(keys)
                    && let Some(placement) = self.plain_sentence(items, &full, typos)
                    && let Some(plain) = placement.sentence
                {
                    let position = items.len().min(1);
                    items.insert(position, plain);
                }
            }
            _ => {
                if let Some(placement) = self.plain_sentence(items, best, typos) {
                    // 整词让位时整句排在第一个词后面
                    let position =
                        (leading_english(items) + usize::from(placement.yields)).min(items.len());
                    let after = match placement.sentence {
                        Some(sentence) => {
                            items.insert(position, sentence);
                            position + 1
                        }
                        None => leading_english(items) + 1,
                    };
                    if let Some(as_typed) = placement.as_typed {
                        items.retain(|c| c.text != as_typed.text);
                        items.insert(after.min(items.len()), as_typed);
                    }
                }
            }
        }
    }

    /// 整段拼音的整句候选：最优切分至少两个音节、且最优路径不止一个词时才有（通常排第一，空格上屏的就是它）。
    /// 整段本身就是词库里的词时不重复；有音节没转成字的不算句子。
    /// 词级已有同文本同读音时不重复插入；上文神经分就绪可提升完整词。同文本不同读音的从 `items` 去掉。
    ///
    /// [`SentencePlacement::yields`] 是「整句让位」，两种情形：
    /// 整段按敲的原样正好是一个词，而整句领先它不到门槛（[`Self::whole_word_margin`]），`shangyiye` 上一页 在前、上衣也 在后；
    /// 词级第一是盖住整段输入的补全词（[`Self::completion_leads`]），`yixinyi` 一心一意 在前、一心一 在后。
    pub(super) fn plain_sentence(
        &self,
        items: &mut Vec<Candidate>,
        best: &Segmentation,
        typos: bool,
    ) -> Option<SentencePlacement> {
        if best.syllables.len() < 2 {
            // 单音节没有整句路径：接了模型时按上文重排同音字
            if best.syllables.first().is_some_and(|s| s.complete) {
                self.promote_contextual_single(items);
            }
            return None;
        }
        let mut paths = self.convert_sentence_paths(&best.patterns(), typos, false, true);
        if paths.is_empty() {
            return None;
        }
        let mut conversion = paths.remove(0);
        // 不按原样读的路径（敲错边 / 模糊音）不许压过「敲的拼音本身就是一个词」：`jineng` 按 `jin eng` 切时
        // 词图里没有 技能，敲错边读出 近藤；`ceshi` 读出 的是。词级候选里有音节正好拼成整段输入的词时退回原样的路径
        if conversion.altered() {
            let letters = best.joined("");
            let spelled_exactly = items
                .iter()
                .any(|c| c.kind == CandidateKind::Chinese && c.syllables.concat() == letters);
            if spelled_exactly {
                paths = self.convert_sentence_paths(&best.patterns(), false, false, true);
                if paths.is_empty() {
                    return None;
                }
                conversion = paths.remove(0);
            }
        }
        if conversion.has_placeholder() {
            return None;
        }
        self.promote_contextual_word(items, &conversion);
        let as_typed = self.as_typed_sentence(items, best, &conversion, &paths);
        let sentence = self.sentence_candidate(items, best, &conversion);
        // 整词让位只看按敲的原样读出的整词：靠模糊音 / 敲错变体才对上的词本来就排在原样命中后面。
        // 整词的分取同一段文字里最高的走法：个人 n-gram 把 工作 + 台 抬得比整词 工作台 高时，按 工作 + 台 的分比。
        // 末尾没打完的音节没读进去时不让（`xiayiz` 只读了 xia yi）：整段不是一个词，词级第一是按整段排的另一个词
        let is_sentence = sentence
            .as_ref()
            .is_some_and(|c| c.kind == CandidateKind::Sentence);
        let margin = self.whole_word_margin(conversion.syllables.len());
        let yields_to_whole_word = is_sentence
            && conversion.syllables.len() == best.syllables.len()
            && paths.iter().any(|whole| {
                whole.word_count() == 1
                    && !whole.altered()
                    && !whole.has_placeholder()
                    && whole.syllables.len() == conversion.syllables.len()
                    && paths
                        .iter()
                        .filter(|p| p.text == whole.text && !p.altered())
                        .any(|p| p.score > conversion.score - margin)
            });
        let yields = yields_to_whole_word
            || (is_sentence && self.completion_leads(items, best, &conversion));
        if sentence.is_none() && as_typed.is_none() {
            return None;
        }
        Some(SentencePlacement {
            sentence,
            yields,
            as_typed,
        })
    }

    /// 最优路径变成的候选。整段本来就是一个词时不出整句；但路径靠敲错变体把整段读成的一个词（`meiganxi` → 没关系）是噪声信道的判断，
    /// 词级查询按原样查不到它，作为普通词候选插到最前。只读了一部分（末尾没打完的音节没算进去）的不插。
    ///
    /// 词级候选里已经有同样的文本：读音也相同就是同一个候选，不重复插、词留在词级排序给它的位置
    ///（有上文且神经分就绪时已采用完整词重排）；读音不同的是按别的读音对上的词
    ///（云端学来的错读音用户词 `我的 wo di` 靠敲错变体对上 `wode`），那条不是这个候选，从 `items` 去掉，整句以正确读音顶上。
    fn sentence_candidate(
        &self,
        items: &mut Vec<Candidate>,
        best: &Segmentation,
        conversion: &Conversion,
    ) -> Option<Candidate> {
        let kind = if conversion.word_count() >= 2 {
            CandidateKind::Sentence
        } else if conversion.altered() && conversion.syllables.len() == best.syllables.len() {
            CandidateKind::Chinese
        } else {
            return None;
        };
        if let Some(index) = items.iter().position(|c| c.text == conversion.text) {
            if items[index].syllables == conversion.syllables {
                return None;
            }
            items.remove(index);
        }
        Some(Candidate {
            text: conversion.text.clone(),
            kind,
            syllables: conversion.syllables.clone(),
            reading: None,
            translation: None,
        })
    }

    /// 整句让整词的门槛：四个音节以上的整词用长词门槛（[`sentence::WHOLE_LONG_WORD_MARGIN`]），其余用 [`sentence::WHOLE_WORD_MARGIN`]。
    fn whole_word_margin(&self, syllables: usize) -> f64 {
        if syllables >= LONG_WORD_SYLLABLES {
            self.interpolation.whole_long_word_margin
        } else {
            self.interpolation.whole_word_margin
        }
    }

    /// 最优路径不是按敲的原样读的时候，按原样读出的整句：每个音节都是敲的那个、至少两个词。
    /// 最优路径会因为敲错变体、模糊音或把末尾音节补长（`pin` 读成 `ping`）而偏离原样；敲的拼音每个音节都合法时，
    /// 用户要的可能就是这几个字拼出来的新词（`quanpin` 全拼 不在词库里，个人词频把 全屏 抬到最优），不留的话候选里完全没有它。
    /// 词级已有按原样对上整段的词时不出（那个词就是原样读法）；前几条路径里没有就不带敲错边再转一次。
    fn as_typed_sentence(
        &self,
        items: &[Candidate],
        best: &Segmentation,
        conversion: &Conversion,
        paths: &[Conversion],
    ) -> Option<Candidate> {
        if best.incomplete_count() > 0 {
            return None;
        }
        let typed: Vec<&str> = best.syllables.iter().map(|s| s.text.as_str()).collect();
        let reads_as_typed = |syllables: &[String]| {
            syllables
                .iter()
                .map(String::as_str)
                .eq(typed.iter().copied())
        };
        if reads_as_typed(&conversion.syllables)
            || items
                .iter()
                .any(|c| c.kind == CandidateKind::Chinese && reads_as_typed(&c.syllables))
        {
            return None;
        }
        let is_as_typed_sentence = |path: &&Conversion| {
            !path.altered()
                && !path.has_placeholder()
                && path.word_count() >= 2
                && reads_as_typed(&path.syllables)
        };
        let found = paths
            .iter()
            .find(is_as_typed_sentence)
            .cloned()
            .or_else(|| {
                self.convert_sentence_paths(&best.patterns(), false, false, false)
                    .iter()
                    .find(is_as_typed_sentence)
                    .cloned()
            })?;
        Some(Candidate {
            text: found.text,
            kind: CandidateKind::Sentence,
            syllables: found.syllables,
            reading: None,
            translation: None,
        })
    }

    /// 词级第一是盖住整段输入的补全词（四个字以上，按敲的原样对上，字母比敲的多）时整句让它：
    /// 整句没读到末尾音节（`yixinyiy` 只读出 一心一）就直接让；整段都读到了（`yixinyi`）再比分，
    /// 补全词的分不低于整句减 [`sentence::COMPLETION_MARGIN`] 才让（`wozhidao` 我知道 不让给 我知道了）。
    fn completion_leads(
        &self,
        items: &[Candidate],
        best: &Segmentation,
        conversion: &Conversion,
    ) -> bool {
        let Some(first) = items.get(leading_english(items)) else {
            return false;
        };
        let typed = best.joined("");
        let covers_input = first.kind == CandidateKind::Chinese
            && first.text.chars().count() >= MIN_COMPLETION_CHARS
            && first.syllables.concat().len() > typed.len()
            && first.syllables.concat().starts_with(&typed);
        if !covers_input {
            return false;
        }
        if conversion.syllables.len() < best.syllables.len() {
            return true;
        }
        let log_total = (self.total_frequency() as f64).max(1.0).ln();
        let completion_score = sentence::transition_log_prob(
            &*self.language_model,
            self.personal(),
            self.context(),
            &first.text,
            sentence::fallback_log_prob(0, log_total),
            0.0,
        ) - self.interpolation.word_penalty;
        completion_score > conversion.score - self.interpolation.completion_margin
    }
}

/// 排在开头的英文候选有几条（整段是英文词、不像拼音带出的英文补全）：整句插在它们后面。
fn leading_english(items: &[Candidate]) -> usize {
    items
        .iter()
        .take_while(|c| c.kind == CandidateKind::English)
        .count()
}
