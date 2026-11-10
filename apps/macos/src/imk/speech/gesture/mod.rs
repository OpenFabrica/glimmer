//! 语音手势的状态与回归测试；对外接口由 SpeechGesture 提供。

mod state;

pub use state::SpeechGesture;

#[cfg(test)]
mod tests;
