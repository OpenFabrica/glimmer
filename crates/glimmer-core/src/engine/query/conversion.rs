//! 整句路径转换、神经重排与音节级变体，共用同一套词图装配。

use crate::correction::{self, typo};
use crate::engine::rescoring::PathUnit;
use crate::engine::{Engine, Learner, MIN_RESCORE_PATHS, RESCORE_PATHS_PER_SYLLABLE};
use crate::fuzzy::Expanded;
use crate::parser::Segmentation;
use crate::sentence::{self, Conversion};

impl Engine {
    /// 跑一次整句转换：主词库 + 用户词（含模糊音与敲错写法，命中的按代价扣分），静态语言模型与个人 n-gram 插值，用户选择次数加分。
    /// `typos` 为假时不加敲错边。
    pub(in crate::engine) fn convert_sentence(
        &self,
        patterns: &[glimmer_dictionary::SyllablePattern<'_>],
        typos: bool,
    ) -> Option<Conversion> {
        self.convert_sentence_with(patterns, typos, false)
    }

    /// 同 [`Self::convert_sentence`]，`whole` 为真时末尾单字母也读（[`sentence::Search::keep_partial`]），只给比分用。
    /// 接了神经重打分器时取前几条路径（按音节数定，见 [`MIN_RESCORE_PATHS`]），按「路径分 + λ·(神经分 − 静态分)」重排（[`Self::rescore_paths`]）：
    /// 神经分替换的是静态二元模型那部分判断，个人 n-gram 插值、用户加分、敲错代价原样保留，尺度也不变（纠错代价等常数照旧适用）。
    /// 返回重排后的第一条（`score` 换成重排后的分，好与别的读法比）；只有一条路径或模型还没给分时原样返回。
    pub(in crate::engine) fn convert_sentence_with(
        &self,
        patterns: &[glimmer_dictionary::SyllablePattern<'_>],
        typos: bool,
        whole: bool,
    ) -> Option<Conversion> {
        self.convert_sentence_paths(patterns, typos, whole, false)
            .into_iter()
            .next()
    }

    /// 同 [`Self::convert_sentence_with`]，但返回重排后的全部路径（第一条最好）。
    /// `whole_word` 为真时，「整段只是一个词、按敲的原样读」的最优读法不在前几条里也带上（[`sentence::Search::whole_word`]），
    /// 给整句与整词比分用；它与别的路径一起参加神经重排，比的是同一把尺子上的分。
    pub(in crate::engine) fn convert_sentence_paths(
        &self,
        patterns: &[glimmer_dictionary::SyllablePattern<'_>],
        typos: bool,
        whole: bool,
        whole_word: bool,
    ) -> Vec<Conversion> {
        let dictionaries = self.all_dictionaries();
        let expanded = self.expand_positions(patterns, typos);
        let k = if self.has_sentence_scorer() {
            (patterns.len() * RESCORE_PATHS_PER_SYLLABLE)
                .max(MIN_RESCORE_PATHS)
                .min(self.rescore_paths)
        } else {
            1
        };
        // 上文取上屏链：分段打、或先选了前面的词之后，剩下这段的第一个词接着前面的词算，不当句首
        let search = sentence::Search {
            keep_partial: whole,
            paths: k,
            initial: self.context(),
            protected_extra: self.typo_costs.protected_extra,
            reading: Some(self.reading_share()),
            whole_word,
        };
        let mut paths = sentence::convert_paths(
            &dictionaries,
            &expanded.positions(),
            search,
            &*self.language_model,
            self.personal(),
            |text| self.learner.weight(text),
            |index, syllable| expanded.cost(index, syllable),
            &mut self.span_cache.borrow_mut(),
        );
        // 与最优路径差得太远的不参与：那种差距多半是个人 n-gram 拉开的
        if paths.len() > 1 {
            let floor = paths[0].score - self.neural_margin;
            paths.retain(|p| p.score >= floor);
            self.rescore_paths(&mut paths, PathUnit::Syllables);
        }
        paths
    }

    /// 每个位置的写法：敲的原样、模糊音，再加音节级敲错变体（`correction::typo`）当带代价的边，
    /// 代价按类别定、按个人敲错表打折。太短的输入（不到 [`correction::MIN_LETTERS`]）、双拼、非末尾带简拼的切分不加敲错变体：
    /// 短串一处编辑几乎总能凑出别的词，双拼敲错一键换掉的是整个声母 / 韵母。不完整的位置（简拼、前缀）本来就按前缀查，不加。
    pub(in crate::engine) fn expand_positions(
        &self,
        patterns: &[glimmer_dictionary::SyllablePattern<'_>],
        typos: bool,
    ) -> Expanded {
        let mut expanded = self.fuzzy.expand(patterns);
        if !typos {
            return expanded;
        }
        let letters: usize = patterns.iter().map(|p| p.text.len()).sum();
        // 非末尾有简拼 / 残缺音节的切分（`kai f a`）本来就不是用户敲的原话，不在它上面再猜敲错
        let inner_abbreviated = patterns
            .iter()
            .take(patterns.len().saturating_sub(1))
            .any(|p| !p.complete);
        if self.shuangpin.is_some() || letters < correction::MIN_LETTERS || inner_abbreviated {
            return expanded;
        }
        for (index, pattern) in patterns.iter().enumerate() {
            if !pattern.complete {
                continue;
            }
            for (text, kind) in typo::variants(pattern.text) {
                let accepted = self.learner.typo_count(pattern.text, text);
                expanded.push_alternative(index, text, self.typo_costs.typo_cost(*kind, accepted));
            }
        }
        expanded
    }

    /// 本地整句转换把最优切分转成的汉字，给云端当参考（问字模式里就是问题的汉字形式）；转不出或有占位音节为空。
    pub(in crate::engine) fn local_guess(&self, segmentations: &[Segmentation]) -> String {
        segmentations
            .first()
            .and_then(|best| self.convert_sentence(&best.patterns(), true))
            .filter(|conversion| !conversion.has_placeholder())
            .map(|conversion| conversion.text)
            .unwrap_or_default()
    }
}
