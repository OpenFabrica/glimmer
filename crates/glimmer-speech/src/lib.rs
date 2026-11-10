//! 平台无关的语音会话。壳提供 16 kHz 单声道 PCM16，消费事件并决定何时上屏。

mod auth;
mod command;
mod config;
mod error;
mod event;
mod protocol;
mod segment;
mod session;
mod transcript;
mod transport;

pub use config::SpeechOptions;
pub use error::SpeechError;
pub use event::SpeechEvent;
pub use session::SpeechSession;
