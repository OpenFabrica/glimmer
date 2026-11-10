//! 从物理按键识别出的语音动作。

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpeechAction {
    StartHold,

    Toggle,

    Finish,

    Cancel,
}
