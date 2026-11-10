//! 语音错误；网络库的错误可能含凭证 URL，不向外透传它的格式化文本。

#[derive(Debug, thiserror::Error)]
pub enum SpeechError {
    #[error("invalid speech configuration")]
    Configuration,

    #[error("speech credentials unavailable")]
    Credentials,

    #[error("speech connection failed")]
    Connection,

    #[error("invalid speech protocol message")]
    Protocol,

    #[error("speech service rejected the session ({0})")]
    Rejected(u64),

    #[error("speech session timed out")]
    Timeout,

    #[error("speech audio queue full or closed")]
    AudioQueue,

    #[error("speech session returned no text")]
    Empty,
}

impl SpeechError {
    pub fn message(&self) -> String {
        match self {
            Self::Configuration => "语音配置无效，请检查识别地址和凭证文件路径".to_owned(),
            Self::Credentials => "无法读取语音凭证，请登录豆包并更新本机测试会话".to_owned(),
            Self::Connection => "语音服务连接失败，请检查网络后重试".to_owned(),
            Self::Protocol => "语音服务返回了无法识别的数据".to_owned(),
            Self::Rejected(code) => format!("语音服务拒绝请求（{code}），请更新登录会话"),
            Self::Timeout => "语音识别等待超时，请重试".to_owned(),
            Self::AudioQueue => "录音传输未能跟上，请重试".to_owned(),
            Self::Empty => "没有识别到文字".to_owned(),
        }
    }
}
