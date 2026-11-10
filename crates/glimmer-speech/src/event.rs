//! 后台会话事件；任何文本都只供预览，是否上屏由壳决定。

use crate::SpeechError;

#[derive(Debug)]
pub enum SpeechEvent {
    /// ASR 会话已就绪。
    Connected,

    /// 当前整段预览，包含服务端对草稿的替换。
    Partial(String),

    /// 服务端 SessionFinished 后的整段最终文本。
    Final(String),

    /// 失败后不会再产生文本事件。
    Failed(SpeechError),
}
