//! 录音薄桥的主线程事件。

pub enum CaptureEvent {
    Started,

    Pcm(Vec<u8>),

    Failed(String),
}
