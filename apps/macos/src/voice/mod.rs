//! macOS 语音基础设施；麦克风与平台 SDK 只停留在这层。

mod capture;
mod event;
mod hud;
mod meter;
mod sink;

pub use hud::{VoiceHud, preview_main};
pub use meter::AudioMeter;

pub use capture::Capture;
pub use event::CaptureEvent;
