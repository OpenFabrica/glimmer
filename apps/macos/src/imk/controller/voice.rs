//! 语音手势的事件入口：实时草稿，结束后自动定稿上屏；Esc 放弃。

use glimmer_platform::{Modifiers, SpeechKey};
use objc2::{DefinedClass, Message};
use objc2_app_kit::{NSEvent, NSEventModifierFlags as Flags, NSEventType};

use super::GlimmerInputController;
use crate::host::{self, VoicePhase};
use crate::imk::speech::{HoldTimer, SpeechAction};
use crate::imk::{TextClient, secure_input};

impl GlimmerInputController {
    fn start_voice(&self, client: TextClient<'_>, holding: bool) -> bool {
        if secure_input::enabled() {
            return false;
        }
        let anchor = client.caret_rect();
        let owned = client.retain_object();
        host::with(|h| {
            if !h.engine.composition().is_empty() {
                h.show_notice("请先完成当前输入", anchor);
            } else {
                h.begin_voice(anchor, owned, holding);
            }
        });
        true
    }

    pub(crate) fn start_held_voice(&self, client: &objc2::runtime::AnyObject) {
        let start = {
            let mut state = self.ivars().borrow_mut();
            state.hold_timer = None;
            state.speech.start_hold()
        };
        let enabled = host::with(|h| {
            h.settings.config().speech.enabled
                && h.voice.is_none()
                && h.active_controller == Some(self.address())
        })
        .unwrap_or(false);
        if start && enabled {
            self.start_voice(TextClient::new(client), true);
        }
    }

    pub(super) fn voice_event(&self, event: &NSEvent, client: TextClient<'_>) -> Option<bool> {
        let (enabled, hold, toggle, phase) = host::with(|h| {
            let config = h.settings.config();
            (
                config.speech.enabled,
                config.shortcut.speech_hold_keys(),
                config.shortcut.speech_keys(),
                h.voice.as_ref().map(|job| (job.phase, job.holding)),
            )
        })?;
        if !enabled {
            self.ivars().borrow_mut().speech.reset();
            self.ivars().borrow_mut().hold_timer = None;
            host::cancel_voice();
            return None;
        }
        let (kind, key) = speech_key_event(event)?;
        if kind == NSEventType::FlagsChanged && key == 61 {
            tracing::info!(
                flags = event.modifierFlags().0,
                recording = phase.is_some(),
                "右 Option 语音事件"
            );
        }
        // 活跃会话先按启动时的模式处理，不能被另一种快捷键重新分派。
        if let Some((phase, holding)) = phase {
            if matches!(
                kind,
                NSEventType::KeyDown | NSEventType::KeyUp | NSEventType::FlagsChanged
            ) {
                let action = if phase == VoicePhase::Finishing {
                    (kind == NSEventType::KeyDown && key == 53).then_some(SpeechAction::Cancel)
                } else {
                    self.ivars().borrow_mut().speech.active_event(
                        holding,
                        key,
                        kind,
                        event.modifierFlags(),
                        kind == NSEventType::KeyDown && event.isARepeat(),
                    )
                };
                if matches!(action, Some(SpeechAction::Finish | SpeechAction::Cancel)) {
                    let mut state = self.ivars().borrow_mut();
                    state.speech.reset();
                    state.hold_timer = None;
                    drop(state);
                }
                match action {
                    Some(SpeechAction::Cancel) => host::cancel_voice(),
                    Some(SpeechAction::Finish) => host::finish_voice(),
                    _ => {}
                }
                // 录音期间的按键只控制语音，不能漏入应用或产生拼音。
                return Some(true);
            }
            return None;
        }
        let action = if kind == NSEventType::FlagsChanged {
            self.ivars()
                .borrow_mut()
                .speech
                .flags_changed(key, event.modifierFlags(), hold, toggle)
        } else if kind == NSEventType::KeyUp {
            self.ivars().borrow_mut().speech.key_up(key)
        } else if kind == NSEventType::KeyDown {
            self.ivars().borrow_mut().speech.key_down();
            let flags = event.modifierFlags();
            let pressed = Modifiers {
                option: flags.contains(Flags::Option),
                shift: flags.contains(Flags::Shift),
                control: flags.contains(Flags::Control),
                command: flags.contains(Flags::Command),
            };
            let text = event
                .charactersIgnoringModifiers()
                .map(|s| s.to_string().to_ascii_lowercase());
            let matches = |trigger: Option<SpeechKey>| {
                trigger.and_then(SpeechKey::combo).is_some_and(|combo| {
                    pressed == combo.modifiers
                        && text.as_deref().and_then(|s| s.chars().next()) == Some(combo.key)
                })
            };
            if matches(hold) {
                if event.isARepeat() {
                    return Some(true);
                }
                self.ivars()
                    .borrow_mut()
                    .speech
                    .begin_combo_hold(key, pressed);
                Some(SpeechAction::StartHold)
            } else if matches(toggle) {
                if event.isARepeat() {
                    return Some(true);
                }
                Some(SpeechAction::Toggle)
            } else {
                None
            }
        } else {
            None
        };
        match action {
            Some(SpeechAction::StartHold) => {
                self.ivars().borrow_mut().hold_timer =
                    Some(HoldTimer::start(self.retain(), client.retain_object()));
                Some(true)
            }
            Some(SpeechAction::Toggle) => Some(self.start_voice(client, false)),
            Some(_) => Some(true),
            None => None,
        }
    }
}

/// 读取语音手势需要的键盘事件；非键盘事件交回普通事件分派。
fn speech_key_event(event: &NSEvent) -> Option<(NSEventType, u16)> {
    let kind = event.r#type();
    if !matches!(
        kind,
        NSEventType::KeyDown | NSEventType::KeyUp | NSEventType::FlagsChanged
    ) {
        // 鼠标事件没有键码；读取会抛出 ObjC 异常，Rust 的 catch_unwind 无法恢复。
        return None;
    }
    Some((kind, event.keyCode()))
}

#[cfg(test)]
mod tests {
    use super::speech_key_event;
    use objc2_app_kit::{NSEvent, NSEventModifierFlags, NSEventType};
    use objc2_foundation::{NSPoint, NSString};

    #[test]
    fn mouse_events_bypass_speech_without_reading_key_code() {
        for kind in [
            NSEventType::LeftMouseDown,
            NSEventType::RightMouseDown,
            NSEventType::OtherMouseDown,
        ] {
            let event = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
                kind, NSPoint::new(0.0, 0.0), NSEventModifierFlags::empty(), 0.0,
                0, None, 0, 1, 1.0,
            ).expect("创建鼠标事件");
            assert_eq!(speech_key_event(&event), None);
        }
    }

    #[test]
    fn keyboard_events_keep_their_type_and_key_code() {
        for (kind, key) in [
            (NSEventType::KeyDown, 15),
            (NSEventType::KeyUp, 15),
            (NSEventType::FlagsChanged, 61),
        ] {
            let text = NSString::from_str("");
            let event = NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
                kind, NSPoint::new(0.0, 0.0), NSEventModifierFlags::Option, 0.0,
                0, None, &text, &text, false, key,
            ).expect("创建键盘事件");
            assert_eq!(speech_key_event(&event), Some((kind, key)));
        }
    }
}
