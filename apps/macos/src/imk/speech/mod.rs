//! 语音输入的按键手势；录音与转写生命周期由 Host 管理。

mod action;
mod gesture;
mod hold_timer;

pub use hold_timer::HoldTimer;

pub use action::SpeechAction;
pub use gesture::SpeechGesture;
