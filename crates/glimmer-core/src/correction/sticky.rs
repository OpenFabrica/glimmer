//! 长串局部修复的跨键复用：断点没动时，下一键沿用上一键选出的那几个修复，不重新枚举与初筛。

use crate::parser;

use super::{Correction, Edit, MAX_LOCAL_LETTERS, candidates_from, locally_eligible};

/// 某个断点上已经选出来的几个修复。逐键输入时断点之后只是越敲越长，窗口里的字母不变，
/// 能用的编辑还是那几处；每键从头枚举变体、逐个跑词图初筛是 5–10 毫秒且随长度增长的重复劳动。
#[derive(Debug, Clone)]
pub struct StickyRepairs {
    /// 选出这些修复时的输入。
    input: String,

    /// 那时原样能完整切分到的最远位置（断点）。
    boundary: usize,

    /// 选中的修复：那一处编辑，与对应 `input` 的纠正后整串。
    repairs: Vec<(Edit, String)>,
}

impl StickyRepairs {
    /// 记下 `input` 上选出的修复。没有修复，或修复窗口还没完全落在输入里（再敲一键窗口会变）时不记。
    pub fn remember(input: &str, shortlisted: &[Correction]) -> Option<Self> {
        let boundary = parser::complete_prefix_len(input);
        if shortlisted.is_empty() || boundary + parser::MAX_SYLLABLE_LEN > input.len() {
            return None;
        }
        Some(Self {
            input: input.to_owned(),
            boundary,
            repairs: shortlisted
                .iter()
                .map(|c| (c.edit.clone(), c.corrected.clone()))
                .collect(),
        })
    }

    /// `input` 是在记下的输入后面接着敲出来的、断点也没动时，把记下的修复接上新敲的字母再验一遍能否完整切分。
    /// 返回 `None` 表示不适用（退格过、改过前面、断点变了），调用方走完整搜索；
    /// 返回空表表示这几处修复眼下都切不完整（末尾音节还没敲完），这一键不纠。
    pub fn extend_to(&self, input: &str) -> Option<Vec<Correction>> {
        if input.len() <= self.input.len()
            || !input.starts_with(&self.input)
            || !locally_eligible(input)
            || parser::complete_prefix_len(input) != self.boundary
        {
            return None;
        }
        let typed_since = &input[self.input.len()..];
        let edits = self
            .repairs
            .iter()
            .map(|(edit, corrected)| (edit.clone(), format!("{corrected}{typed_since}")))
            .collect();
        Some(
            candidates_from(input, edits, MAX_LOCAL_LETTERS)
                .into_iter()
                .filter(|c| c.segmentation.incomplete_count() == 0)
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::super::local_candidates;
    use super::*;

    /// `yig` 少了一个 e：断点在 `…xiayi` 之后。
    const TYPED: &str = "zhegewentixuyaozaixiayigbanbenlimian";

    fn repairs(input: &str) -> StickyRepairs {
        let found = local_candidates(input);
        assert!(!found.is_empty(), "{input} 应当有局部修复");
        StickyRepairs::remember(input, &found).expect("窗口已在输入里")
    }

    #[test]
    fn next_keys_reuse_the_same_repairs() {
        let sticky = repairs(TYPED);
        let longer = format!("{TYPED}jiejue");
        let reused = sticky.extend_to(&longer).expect("接着敲的应当复用");
        let fresh = local_candidates(&longer);
        // 复用的每一条都在完整搜索的结果里，编辑与纠正后的串逐字相同
        assert!(!reused.is_empty());
        for correction in &reused {
            assert_eq!(correction.original, longer);
            assert!(fresh.contains(correction), "{correction:?}");
        }
        assert!(
            reused
                .iter()
                .any(|c| c.corrected == "zhegewentixuyaozaixiayigebanbenlimianjiejue")
        );
    }

    #[test]
    fn unfinished_last_syllable_gives_no_repair_this_key() {
        let sticky = repairs(TYPED);
        // 末尾 `j` 还没敲完：没有一处编辑能让整段完整，这一键不纠，也不用退回完整搜索
        assert_eq!(sticky.extend_to(&format!("{TYPED}j")), Some(Vec::new()));
    }

    #[test]
    fn edits_before_the_end_fall_back_to_a_full_search() {
        let sticky = repairs(TYPED);
        // 原样、退格、改了前面的字母：都不是「接着敲」
        assert!(sticky.extend_to(TYPED).is_none());
        assert!(sticky.extend_to(&TYPED[..TYPED.len() - 1]).is_none());
        assert!(sticky.extend_to(&format!("a{TYPED}b")).is_none());
        // 把断点处补对了：断点往后挪，记下的修复作废
        let fixed = TYPED.replace("yigban", "yigeban");
        assert!(sticky.extend_to(&format!("{fixed}jie")).is_none());
    }

    #[test]
    fn nothing_is_remembered_before_the_window_settles() {
        // 断点后还不到一个最长音节：再敲一键修复窗口会变，不记
        let short = "zhegewentixuyaozaixiayigba";
        let found = local_candidates(short);
        assert!(StickyRepairs::remember(short, &found).is_none());
        assert!(StickyRepairs::remember(TYPED, &[]).is_none());
    }
}
