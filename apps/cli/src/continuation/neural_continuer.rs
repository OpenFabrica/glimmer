use glimmer_neural::CharScorer;

use super::continuer::Continuer;
use super::point::Point;
use super::{ANSWER_CHARS, SUGGESTIONS};

/// 本地字级模型续写：头两个字束搜索、之后贪心（见 `CharScorer::continuations`）。
pub struct NeuralContinuer {
    /// 加载好的模型。
    scorer: CharScorer,
}

impl NeuralContinuer {
    pub fn new(scorer: CharScorer) -> Self {
        Self { scorer }
    }
}

impl Continuer for NeuralContinuer {
    fn name(&self) -> &str {
        "本地字级模型（束搜索）"
    }

    fn suggest(&mut self, point: &Point) -> Vec<String> {
        match self
            .scorer
            .continuations(&point.context, SUGGESTIONS, ANSWER_CHARS)
        {
            Ok(found) => found.into_iter().map(|(text, _)| text).collect(),
            Err(error) => {
                tracing::warn!(%error, "字级模型续写失败，这个点当没弹");
                Vec::new()
            }
        }
    }
}
