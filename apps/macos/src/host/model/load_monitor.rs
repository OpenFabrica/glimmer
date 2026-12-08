//! 等本地整句模型后台加载的定时器：加载完的那一刻要有人把它接到 Engine 上。

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_foundation::{NSObject, NSObjectProtocol, NSTimer};

/// 等模型加载的间隔：加载要几百毫秒到几秒，接上晚几十毫秒无妨。
const LOAD_INTERVAL: f64 = 0.1;

pub struct ModelLoadMonitor {
    /// 等模型加载的定时器；没在加载为 `None`。
    loading: Option<Retained<NSTimer>>,

    mtm: MainThreadMarker,
}

impl ModelLoadMonitor {
    pub fn new(mtm: MainThreadMarker) -> Self {
        Self { loading: None, mtm }
    }

    /// 模型在后台加载：定时看一眼接上没有。按键路径也会看，但用户停键后没人再看，接上的那一刻就没人知道。
    pub fn watch_loading(&mut self) {
        if self.loading.is_some() {
            return;
        }
        let target = ModelLoadTicker::new(self.mtm);
        let timer = unsafe {
            NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(
                LOAD_INTERVAL,
                &target,
                sel!(attach:),
                None,
                true,
            )
        };
        self.loading = Some(timer);
    }

    /// 加载有结果了（接上、失败或卸掉）：不再看。
    pub fn stop_watching(&mut self) {
        if let Some(timer) = self.loading.take() {
            timer.invalidate();
        }
    }
}

define_class!(
    // SAFETY: NSObject 没有子类化要求；没有实现 Drop。
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = ()]
    struct ModelLoadTicker;

    impl ModelLoadTicker {
        #[unsafe(method(attach:))]
        fn attach(&self, _timer: Option<&AnyObject>) {
            let done = crate::imk::catch_panic("attach", || {
                crate::host::with(|h| h.attach_loaded_model());
            });
            if done.is_none() {
                crate::imk::recover_from_panic(None);
            }
        }
    }

    unsafe impl NSObjectProtocol for ModelLoadTicker {}
);

impl ModelLoadTicker {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = mtm.alloc::<Self>().set_ivars(());
        unsafe { msg_send![super(this), init] }
    }
}
