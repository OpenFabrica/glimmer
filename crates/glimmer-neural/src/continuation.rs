//! 无拼音续写：只给前文，让字级模型往后写几条互不相同的开头。
//!
//! 只有续写评测（`glimmer-cli --eval-continue`）在用，输入法的排序不走这里。
//! 头两个字用束搜索（一条续写有没有用，看的就是开头两个字对不对，所以要的是联合概率最高的几个「两字开头」，
//! 普通束搜索跑到底会留下一堆只差末尾的近似重复）；两字之后每条各自贪心往下接。

use candle_core::{D, Tensor};

use crate::model::PrefixCache;
use crate::vocab::EOS;
use crate::{CharScorer, NeuralError};

/// 头两个字的束宽。
const BEAM_WIDTH: usize = 8;

/// 用束搜索定下来的开头字数。
const HEAD_CHARS: usize = 2;

/// 特殊 token 的个数（`<pad>` / `<unk>` / `<eos>`），编号在它之前的不当字写出来。
const SPECIAL_TOKENS: u32 = 3;

impl CharScorer {
    /// 接在 `context` 后面的 `count` 条续写，每条最多 `max_chars` 个字，连同它的 `log P(续写 | 前文)`；
    /// 按头两个字的联合概率从高到低排，任意两条的头两个字不同。模型在某一步最想写的是行尾就停在那里。
    pub fn continuations(
        &self,
        context: &str,
        count: usize,
        max_chars: usize,
    ) -> Result<Vec<(String, f64)>, NeuralError> {
        if count == 0 || max_chars == 0 {
            return Ok(Vec::new());
        }
        let limit = self.model.config().context;
        let full: Vec<u32> = std::iter::once(EOS)
            .chain(self.vocab.encode(context))
            .collect();
        // 与 `score` 一样：缓存的是前文去掉最后一个 token 的部分，最后一个 token 放在每一行开头；前文太长从左边截
        let (last, head) = full.split_last().expect("has eos");
        let room = limit.saturating_sub(max_chars + 1);
        let head = &head[head.len().saturating_sub(room)..];
        let cache = self.model.prefix_cache(head)?;

        // 第一段：束搜索定头两个字
        let mut beams: Vec<(Vec<u32>, f64)> = vec![(Vec::new(), 0.0)];
        for _ in 0..HEAD_CHARS.min(max_chars) {
            let batch: Vec<&[u32]> = beams.iter().map(|(tokens, _)| tokens.as_slice()).collect();
            let rows = self.next_log_probs(&cache, *last, &batch)?;
            let mut expanded = Vec::with_capacity(beams.len() * BEAM_WIDTH);
            for ((tokens, score), row) in beams.iter().zip(&rows) {
                for (token, log_prob) in top_tokens(row, BEAM_WIDTH) {
                    let mut next = tokens.clone();
                    next.push(token);
                    expanded.push((next, score + f64::from(log_prob)));
                }
            }
            expanded.sort_by(|a, b| b.1.total_cmp(&a.1));
            expanded.truncate(BEAM_WIDTH);
            beams = expanded;
        }
        beams.truncate(count);

        // 第二段：每条各自贪心。`beams` 已按头两个字的分排好，名次不再变；
        // 写到行尾（最想写的是特殊 token）的那条退出 `alive`，剩下的长度始终一样，能拼成一个 batch
        let mut alive: Vec<usize> = (0..beams.len()).collect();
        for _ in HEAD_CHARS..max_chars {
            if alive.is_empty() {
                break;
            }
            let batch: Vec<&[u32]> = alive.iter().map(|&i| beams[i].0.as_slice()).collect();
            let rows = self.next_log_probs(&cache, *last, &batch)?;
            let mut still = Vec::with_capacity(alive.len());
            for (&i, row) in alive.iter().zip(&rows) {
                if let Some((token, log_prob)) = best_token(row)
                    && token >= SPECIAL_TOKENS
                {
                    beams[i].0.push(token);
                    beams[i].1 += f64::from(log_prob);
                    still.push(i);
                }
            }
            alive = still;
        }
        Ok(beams
            .into_iter()
            .map(|(tokens, score)| (self.vocab.decode(&tokens), score))
            .filter(|(text, _)| !text.is_empty())
            .collect())
    }

    /// 每条束的下一个字的 log 概率分布（`[束数][字表]`）。每行是「前文最后一个 token + 这条已写的字」，取最后一个位置的输出。
    fn next_log_probs(
        &self,
        cache: &PrefixCache,
        last: u32,
        beams: &[&[u32]],
    ) -> Result<Vec<Vec<f32>>, NeuralError> {
        let width = beams[0].len() + 1;
        let mut flat = Vec::with_capacity(beams.len() * width);
        for tokens in beams {
            flat.push(last);
            flat.extend_from_slice(tokens);
        }
        let idx = Tensor::from_vec(flat, (beams.len(), width), self.model.device())?;
        let log_probs = self.model.log_probs_after(cache, &idx)?;
        Ok(log_probs
            .narrow(1, width - 1, 1)?
            .squeeze(D::Minus2)?
            .to_vec2::<f32>()?)
    }
}

/// 一行分布里分最高的 `k` 个普通字（特殊 token 不算），从高到低。
fn top_tokens(row: &[f32], k: usize) -> Vec<(u32, f32)> {
    let mut tokens: Vec<(u32, f32)> = row
        .iter()
        .enumerate()
        .skip(SPECIAL_TOKENS as usize)
        .map(|(id, &log_prob)| (id as u32, log_prob))
        .collect();
    tokens.sort_unstable_by(|a, b| b.1.total_cmp(&a.1));
    tokens.truncate(k);
    tokens
}

/// 一行分布里分最高的 token（含特殊 token：贪心阶段靠它知道模型想停）。
fn best_token(row: &[f32]) -> Option<(u32, f32)> {
    row.iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(b.1))
        .map(|(id, &log_prob)| (id as u32, log_prob))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn top_tokens_skip_special_tokens_and_sort_descending() {
        let row = [-0.1, -0.2, -0.3, -5.0, -1.0, -3.0];
        assert_eq!(top_tokens(&row, 2), [(4, -1.0), (5, -3.0)]);
        assert_eq!(top_tokens(&row, 9).len(), 3);
    }

    #[test]
    fn best_token_may_be_the_end_of_line() {
        assert_eq!(best_token(&[-9.0, -9.0, -0.5, -1.0]), Some((2, -0.5)));
        assert_eq!(best_token(&[]), None);
    }

    /// 真模型：条数、长度、开头互不相同。没有随包模型就跳过。
    #[test]
    fn continuations_differ_in_their_first_two_characters() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/model");
        let Ok(scorer) = CharScorer::load(&dir) else {
            eprintln!("没有随包模型，跳过");
            return;
        };
        let found = scorer.continuations("我今天想去", 3, 8).unwrap();
        assert_eq!(found.len(), 3, "{found:?}");
        let mut heads: Vec<String> = found
            .iter()
            .map(|(text, _)| text.chars().take(2).collect())
            .collect();
        heads.dedup();
        assert_eq!(heads.len(), 3, "{found:?}");
        for (text, score) in &found {
            assert!(text.chars().count() <= 8 && *score < 0.0, "{found:?}");
        }
        // 前文超长、字数上限很小都不报错
        let long: String = "很长的前文。".repeat(60);
        assert!(scorer.continuations(&long, 3, 12).unwrap().len() <= 3);
        assert_eq!(scorer.continuations("你好", 2, 1).unwrap().len(), 2);
    }
}
