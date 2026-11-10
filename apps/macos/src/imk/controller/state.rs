//! 每个 IMK 控制器独有的按键手势，失焦时一起清理。

use crate::imk::ShiftTap;
use crate::imk::speech::{HoldTimer, SpeechGesture};

#[derive(Default)]
pub struct ControllerState {
    pub shift: ShiftTap,

    pub hold_timer: Option<HoldTimer>,

    pub speech: SpeechGesture,
}

impl ControllerState {
    pub fn reset(&mut self) {
        self.hold_timer = None;
        self.shift.reset();
        self.speech.reset();
    }
}
