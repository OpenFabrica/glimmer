//! 主线程对后台会话的控制。

pub(crate) enum Command {
    Finish,

    Cancel,
}
