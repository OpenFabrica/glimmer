//! 长按达到 180 ms 后才启动录音，Fn 快点或 Fn + 功能键不会开启麦克风。

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_foundation::{NSObject, NSObjectProtocol, NSTimer};

use crate::imk::GlimmerInputController;

pub struct HoldTimer {
    timer: Retained<NSTimer>,
}

impl HoldTimer {
    pub fn start(
        controller: Retained<GlimmerInputController>,
        client: Retained<AnyObject>,
    ) -> Self {
        let mtm = MainThreadMarker::new().expect("按键在主线程");
        let target = mtm.alloc::<HoldTarget>().set_ivars((controller, client));
        let target: Retained<HoldTarget> = unsafe { msg_send![super(target), init] };
        let timer = unsafe {
            NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(
                0.18,
                &target,
                sel!(fire:),
                None,
                false,
            )
        };
        Self { timer }
    }
}

impl Drop for HoldTimer {
    fn drop(&mut self) {
        self.timer.invalidate();
    }
}

define_class!(
    // SAFETY: NSObject 无子类化要求，回调与控制器均限于主线程。
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = (Retained<GlimmerInputController>, Retained<AnyObject>)]
    struct HoldTarget;
    impl HoldTarget {
        #[unsafe(method(fire:))]
        fn fire(&self, _timer: Option<&AnyObject>) {
            let (controller, client) = self.ivars();
            if crate::imk::catch_panic("语音长按", || controller.start_held_voice(client)).is_none() {
                crate::host::cancel_voice();
            }
        }
    }
    unsafe impl NSObjectProtocol for HoldTarget {}
);
