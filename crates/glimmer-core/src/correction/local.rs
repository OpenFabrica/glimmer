//! 长串只在完整音节断点附近生成一处编辑，避免随全长扩张修复窗口。

use std::collections::HashSet;

use crate::parser;

use super::{Correction, MAX_LETTERS, candidates_from, variants};

/// 单处局部修复的输入上限；超过时保留原候选，不把整段放进编辑搜索。
pub const MAX_LOCAL_LETTERS: usize = 128;

/// 仅 25–128 个小写 ASCII 字母进入局部修复；其他输入返回假。
pub fn locally_eligible(input: &str) -> bool {
    (MAX_LETTERS + 1..=MAX_LOCAL_LETTERS).contains(&input.len())
        && input.bytes().all(|b| b.is_ascii_lowercase())
}

/// 返回可完整切分的修复，编辑位置对应完整输入。原样可完整切分时不介入。
/// 窗口为断点前后各一个最长音节；不是任意位置的全局编辑距离搜索。
pub fn local_candidates(input: &str) -> Vec<Correction> {
    if !locally_eligible(input) {
        return Vec::new();
    }
    let boundary = parser::complete_prefix_len(input);
    if boundary == input.len() {
        return Vec::new();
    }
    let start = boundary.saturating_sub(parser::MAX_SYLLABLE_LEN);
    let end = (boundary + parser::MAX_SYLLABLE_LEN).min(input.len());
    let mut seen = HashSet::new();
    let edits = variants(&input[start..end])
        .into_iter()
        .filter_map(|(edit, local)| {
            let corrected = format!("{}{}{}", &input[..start], local, &input[end..]);
            seen.insert(corrected.clone())
                .then(|| (edit.shifted(start), corrected))
        })
        .collect();
    candidates_from(input, edits, MAX_LOCAL_LETTERS)
        .into_iter()
        .filter(|c| c.segmentation.incomplete_count() == 0)
        .collect()
}
