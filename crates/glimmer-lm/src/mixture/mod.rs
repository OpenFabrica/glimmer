//! 两个语言模型按概率插值，供独立数据迁移实验使用。

#[cfg(test)]
mod tests;

use glimmer_core::english::NgramHistory;
use glimmer_core::sentence::{Context, LanguageModel};

use crate::{LmError, NgramModel};

/// `P = (1-weight)·P_primary + weight·P_secondary`。
///
/// 未知词在对应模型的质量为零，两边都未知才交回 Core。端点严格等价于原模型。
/// 中间权重仅混合打分；上下文后继召回沿用主模型，避免把两份不可比计数混在一起。
pub struct MixtureModel {
    primary: NgramModel,

    secondary: NgramModel,

    weight: f64,
}

impl MixtureModel {
    /// 权重必须有限且在 `[0, 1]` 内，否则返回 `LmError::InvalidWeight`。
    pub fn new(primary: NgramModel, secondary: NgramModel, weight: f64) -> Result<Self, LmError> {
        if !weight.is_finite() || !(0.0..=1.0).contains(&weight) {
            return Err(LmError::InvalidWeight);
        }
        Ok(Self {
            primary,
            secondary,
            weight,
        })
    }

    fn combine(&self, primary: Option<f64>, secondary: Option<f64>) -> Option<f64> {
        let a = primary.map(|p| p + (-self.weight).ln_1p());
        let b = secondary.map(|p| p + self.weight.ln());
        match (a, b) {
            (Some(a), Some(b)) => {
                let high = a.max(b);
                Some(high + ((a - high).exp() + (b - high).exp()).ln())
            }
            (Some(p), None) | (None, Some(p)) => Some(p),
            (None, None) => None,
        }
    }
}

impl LanguageModel for MixtureModel {
    fn log_prob(&self, context: Context<'_>, word: &str) -> Option<f64> {
        if self.weight == 0.0 {
            return self.primary.log_prob(context, word);
        }
        if self.weight == 1.0 {
            return self.secondary.log_prob(context, word);
        }
        self.combine(
            self.primary.log_prob(context, word),
            self.secondary.log_prob(context, word),
        )
    }

    fn log_probs(&self, history: NgramHistory<'_>, words: &[&str]) -> Vec<Option<f64>> {
        if self.weight == 0.0 {
            return self.primary.log_probs(history, words);
        }
        if self.weight == 1.0 {
            return self.secondary.log_probs(history, words);
        }
        self.primary
            .log_probs(history, words)
            .into_iter()
            .zip(self.secondary.log_probs(history, words))
            .map(|(a, b)| self.combine(a, b))
            .collect()
    }

    fn successors(
        &self,
        history: NgramHistory<'_>,
        keep: &mut dyn FnMut(&str) -> bool,
    ) -> Vec<(String, u32)> {
        if self.weight == 1.0 {
            self.secondary.successors(history, keep)
        } else {
            self.primary.successors(history, keep)
        }
    }
}
