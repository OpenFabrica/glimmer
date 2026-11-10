//! 语音预览的界面阶段。

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum VoicePhase {
    Starting,

    Recording,

    Finishing,

    Ready,
}
