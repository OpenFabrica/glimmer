//! 语音期间的主线程轮询，不在录音或网络回调里操作窗口。

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_foundation::{NSObject, NSObjectProtocol, NSTimer};

pub struct VoiceMonitor {
    timer: Retained<NSTimer>,
}

impl VoiceMonitor {
    pub fn start(mtm: MainThreadMarker) -> Self {
        let target = mtm.alloc::<VoiceTicker>().set_ivars(());
        let target: Retained<VoiceTicker> = unsafe { msg_send![super(target), init] };
        let timer = unsafe {
            NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(
                0.05,
                &target,
                sel!(tick:),
                None,
                true,
            )
        };
        Self { timer }
    }
}

impl Drop for VoiceMonitor {
    fn drop(&mut self) {
        self.timer.invalidate();
    }
}

define_class!(
    // SAFETY: NSObject 没有子类化要求，界面与 Host 的访问限于主线程。
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = ()]
    struct VoiceTicker;
    impl VoiceTicker {
        #[unsafe(method(tick:))]
        fn tick(&self, _timer: Option<&AnyObject>) {
            if crate::imk::catch_panic("语音轮询", || {
                if let Some(update) = crate::host::with(|h| h.poll_voice()).flatten() { update.apply(); }
            }).is_none() {
                super::cancel_voice();
            }
        }
    }
    unsafe impl NSObjectProtocol for VoiceTicker {}
);
