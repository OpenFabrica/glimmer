use glimmer_predict::CloudContinuer;

use super::continuer::Continuer;
use super::point::Point;
use super::{ANSWER_CHARS, SUGGESTIONS};

/// 云端续写：每个预测点发一次请求（要花钱），自己数发了几次、败了几次。
pub struct CloudRun {
    /// 云端接口。
    client: CloudContinuer,

    /// 发出去的请求数。
    pub requests: usize,

    /// 其中失败（超时、接口报错、空回复）的次数。
    pub failures: usize,
}

impl CloudRun {
    pub fn new(client: CloudContinuer) -> Self {
        Self {
            client,
            requests: 0,
            failures: 0,
        }
    }
}

impl Continuer for CloudRun {
    fn name(&self) -> &str {
        "云端"
    }

    fn suggest(&mut self, point: &Point) -> Vec<String> {
        self.requests += 1;
        match self
            .client
            .continuations(&point.context, SUGGESTIONS, ANSWER_CHARS)
        {
            Ok(found) => found,
            Err(error) => {
                self.failures += 1;
                tracing::warn!(%error, "云端续写失败，这个点当没弹");
                Vec::new()
            }
        }
    }
}
