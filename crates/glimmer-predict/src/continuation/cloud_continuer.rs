use super::prompt;
use crate::chat_client::ChatClient;
use crate::config::PredictConfig;
use crate::error::PredictError;

/// 回复的 token 上限：三条十来个字的续写。
const MAX_TOKENS: u32 = 120;

/// 云端续写：前文进、几条续写出。阻塞调用，自带一个单线程运行时。
pub struct CloudContinuer {
    /// 聊天接口。
    client: ChatClient,

    /// 跑请求的运行时。
    runtime: tokio::runtime::Runtime,
}

impl CloudContinuer {
    /// 按云联想的配置（地址、模型、密钥、超时）建；密钥缺失当场报错。
    pub fn new(config: &PredictConfig) -> Result<Self, PredictError> {
        let api_key = config
            .resolve_api_key()
            .ok_or_else(|| PredictError::MissingApiKey(config.api_key_env.clone()))?;
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        Ok(Self {
            client: ChatClient::new(config, api_key),
            runtime,
        })
    }

    /// 接在 `before` 后面的最多 `count` 条续写，每条截到 `max_chars` 个字。发一次请求。
    pub fn continuations(
        &self,
        before: &str,
        count: usize,
        max_chars: usize,
    ) -> Result<Vec<String>, PredictError> {
        let user = prompt::user_prompt(before, count, max_chars);
        let content =
            self.runtime
                .block_on(self.client.chat(prompt::SYSTEM_PROMPT, &user, MAX_TOKENS))?;
        Ok(prompt::parse_reply(&content, before, count, max_chars))
    }
}
