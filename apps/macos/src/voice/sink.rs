//! FFI 回调的有界队列；主线程来不及处理时显式报错，不悄悄丢音频。

use std::sync::{atomic::AtomicBool, mpsc::SyncSender};

use super::event::CaptureEvent;

pub(super) struct CaptureSink {
    pub sender: SyncSender<CaptureEvent>,

    pub overflow: AtomicBool,
}
