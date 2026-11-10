//! 语音状态窗口，显示面交给共享渲染器；本模块只负责位图、位置与窗口生命周期。

mod preview;
mod window;

pub use preview::preview_main;
pub use window::VoiceHud;
