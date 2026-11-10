//! AVAudioEngine 的所有权与回调边界。只在主线程创建和销毁。

use std::{
    ffi::c_void,
    ptr::NonNull,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
    },
};

use objc2::MainThreadMarker;

use super::{event::CaptureEvent, sink::CaptureSink};

unsafe extern "C" {
    fn glimmer_audio_start(
        callback: unsafe extern "C" fn(*mut c_void, i32, *const u8, usize),
        context: *mut c_void,
    ) -> *mut c_void;
    fn glimmer_audio_stop(pointer: *mut c_void);
}

pub struct Capture {
    handle: Option<NonNull<c_void>>,

    sink: Box<CaptureSink>,

    events: Receiver<CaptureEvent>,

    _main_thread: MainThreadMarker,
}

impl Capture {
    pub fn start(mtm: MainThreadMarker) -> Option<Self> {
        let (sender, events) = mpsc::sync_channel(256);
        let mut sink = Box::new(CaptureSink {
            sender,
            overflow: AtomicBool::new(false),
        });
        // SAFETY: sink 的堆地址在 Capture 生存期内稳定；stop 清空原生回调且等待在途回调完成后才释放它。
        let handle = NonNull::new(unsafe {
            glimmer_audio_start(callback, (&mut *sink as *mut CaptureSink).cast())
        })?;
        Some(Self {
            handle: Some(handle),
            sink,
            events,
            _main_thread: mtm,
        })
    }

    pub fn poll(&self) -> Option<CaptureEvent> {
        if self.sink.overflow.swap(false, Ordering::Relaxed) {
            return Some(CaptureEvent::Failed("录音处理未能跟上，请重试".to_owned()));
        }
        self.events.try_recv().ok()
    }

    pub fn stop(&mut self) {
        if let Some(handle) = self.handle.take() {
            // SAFETY: 原生 handle 只释放一次，回调清空后 Rust 队列仍可排空。
            unsafe { glimmer_audio_stop(handle.as_ptr()) };
        }
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        // SAFETY: handle 来自 bridge_retained；这里只转移并释放一次，且仍在主线程。
        self.stop();
    }
}

unsafe extern "C" fn callback(context: *mut c_void, kind: i32, bytes: *const u8, len: usize) {
    // SAFETY: 原生薄桥在持锁期间调用，close 返回前不会释放 context；音频 bytes 只在本次调用内借用。
    let sink = unsafe { &*context.cast::<CaptureSink>() };
    let event = match kind {
        0 => CaptureEvent::Started,
        1 if !bytes.is_null() && len <= 64 * 1024 => {
            CaptureEvent::Pcm(unsafe { std::slice::from_raw_parts(bytes, len) }.to_vec())
        }
        2 if !bytes.is_null() && len <= 4096 => CaptureEvent::Failed(
            String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(bytes, len) }).into_owned(),
        ),
        _ => CaptureEvent::Failed("录音回调返回了无效数据".to_owned()),
    };
    if sink.sender.try_send(event).is_err() {
        sink.overflow.store(true, Ordering::Relaxed);
    }
}
