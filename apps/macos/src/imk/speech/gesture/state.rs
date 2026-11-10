//! 语音手势：长按键按下开始、松开结束；免按物理键独立松开后触发，组合键不误启动。

use glimmer_platform::{Modifiers, SpeechKey};
use objc2_app_kit::{NSEventModifierFlags as Flags, NSEventType};

use crate::imk::speech::SpeechAction;

#[derive(Default)]
pub struct SpeechGesture {
    held: Option<u16>,

    hold_started: bool,

    held_modifiers: Option<Modifiers>,

    toggle_pending: Option<u16>,
}

impl SpeechGesture {
    pub fn flags_changed(
        &mut self,
        key: u16,
        flags: Flags,
        hold: Option<SpeechKey>,
        toggle: Option<SpeechKey>,
    ) -> Option<SpeechAction> {
        if let Some(action) = self.release_hold(key, flags) {
            return Some(action);
        }
        if self.toggle_pending == Some(key) && !physical_down(key, flags) {
            self.toggle_pending = None;
            return Some(SpeechAction::Toggle);
        }
        if physical_key(hold) == Some(key) && independent(key, flags) {
            if self.held.replace(key).is_none() {
                return Some(SpeechAction::StartHold);
            }
        } else if physical_key(toggle) == Some(key) && independent(key, flags) {
            self.toggle_pending = Some(key);
        } else {
            self.toggle_pending = None;
        }
        None
    }

    pub fn key_down(&mut self) {
        self.toggle_pending = None;
        if !self.hold_started {
            self.held = None;
            self.held_modifiers = None;
        }
    }

    pub fn start_hold(&mut self) -> bool {
        self.hold_started = self.held.is_some();
        self.hold_started
    }

    pub fn begin_combo_hold(&mut self, key: u16, modifiers: Modifiers) {
        self.held = Some(key);
        self.held_modifiers = Some(modifiers);
    }

    pub fn key_up(&mut self, key: u16) -> Option<SpeechAction> {
        if self.held == Some(key) {
            self.end_hold()
        } else {
            None
        }
    }

    /// 免按模式下修饰键也可结束；长按模式自身的重复 flagsChanged 除外。
    pub fn modifier_stops(&self, key: u16, flags: Flags) -> bool {
        if self.held.is_some() {
            return false;
        }
        match key {
            56 | 60 => flags.contains(Flags::Shift),
            58 | 61 => flags.contains(Flags::Option),
            59 | 62 => flags.contains(Flags::Control),
            54 | 55 => flags.contains(Flags::Command),
            57 => true,
            63 => flags.contains(Flags::Function),
            _ => false,
        }
    }

    /// 已在录音中的按键。长按只认起始键释放，免按认下一次按下；不会在录音中切换模式。
    pub fn active_event(
        &mut self,
        holding: bool,
        key: u16,
        kind: NSEventType,
        flags: Flags,
        repeated: bool,
    ) -> Option<SpeechAction> {
        if kind == NSEventType::KeyDown {
            if repeated {
                return None;
            }
            return if key == 53 {
                Some(SpeechAction::Cancel)
            } else if holding {
                None
            } else {
                Some(SpeechAction::Finish)
            };
        }
        if holding {
            if kind == NSEventType::KeyUp {
                self.key_up(key)
            } else if kind == NSEventType::FlagsChanged {
                self.release_hold(key, flags)
            } else {
                None
            }
        } else if kind == NSEventType::FlagsChanged && self.modifier_stops(key, flags) {
            Some(SpeechAction::Finish)
        } else {
            None
        }
    }

    fn release_hold(&mut self, key: u16, flags: Flags) -> Option<SpeechAction> {
        let combo_released = self.held_modifiers.is_some_and(|required| {
            (required.control && !flags.contains(Flags::Control))
                || (required.option && !flags.contains(Flags::Option))
                || (required.shift && !flags.contains(Flags::Shift))
                || (required.command && !flags.contains(Flags::Command))
        });
        if self.held.is_some()
            && (combo_released || (self.held == Some(key) && !physical_down(key, flags)))
        {
            self.end_hold()
        } else {
            None
        }
    }

    fn end_hold(&mut self) -> Option<SpeechAction> {
        self.held = None;
        self.held_modifiers = None;
        std::mem::take(&mut self.hold_started).then_some(SpeechAction::Finish)
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

fn physical_key(key: Option<SpeechKey>) -> Option<u16> {
    match key {
        Some(SpeechKey::Function) => Some(63),
        Some(SpeechKey::RightOption) => Some(61),
        _ => None,
    }
}

fn physical_down(key: u16, flags: Flags) -> bool {
    match key {
        63 => flags.contains(Flags::Function),
        // 物理右键已由 keyCode=61 确认。IMK 事件可能只保留标准修饰标志；
        // 有设备侧标志时仍用它，避免左 Option 尚未松开时误判右键释放。
        61 => {
            let sides = flags.0 & 0x60;
            if sides == 0 {
                flags.contains(Flags::Option)
            } else {
                sides & 0x40 != 0
            }
        }
        _ => false,
    }
}

fn independent(key: u16, flags: Flags) -> bool {
    let normal = flags
        .intersection(Flags::DeviceIndependentFlagsMask)
        .difference(Flags::CapsLock | Flags::NumericPad);
    physical_down(key, flags)
        && match key {
            63 => normal == Flags::Function,
            61 => normal == Flags::Option && flags.0 & 0x20 == 0,
            _ => false,
        }
}
