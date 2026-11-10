//! 活跃录音中的长按、免按与取消规则。

use crate::imk::speech::{SpeechAction, SpeechGesture};
use glimmer_platform::{Modifiers, SpeechKey};
use objc2_app_kit::{NSEventModifierFlags as Flags, NSEventType};

#[test]
fn active_hold_is_not_stopped_by_other_modifiers() {
    let mut gesture = SpeechGesture::default();
    gesture.flags_changed(63, Flags::Function, Some(SpeechKey::Function), None);
    assert!(gesture.start_hold());
    for (key, flag) in [
        (56, Flags::Shift),
        (59, Flags::Control),
        (61, Flags::Option),
        (55, Flags::Command),
    ] {
        assert!(
            !gesture.modifier_stops(key, Flags::Function | flag),
            "长按时其他修饰键不应停录"
        );
    }
    assert_eq!(
        gesture.flags_changed(63, Flags::empty(), Some(SpeechKey::Function), None),
        Some(SpeechAction::Finish)
    );
}

#[test]
fn custom_combo_hold_finishes_on_matching_key_up() {
    let mut gesture = SpeechGesture::default();
    gesture.begin_combo_hold(15, Modifiers::CONTROL);
    assert!(gesture.start_hold());
    assert_eq!(gesture.key_up(14), None);
    assert_eq!(gesture.key_up(15), Some(SpeechAction::Finish));
    assert_eq!(gesture.key_up(15), None);
}
#[test]
fn recording_modes_follow_their_instructions_and_escape_cancels_both() {
    for holding in [true, false] {
        let mut gesture = SpeechGesture::default();
        if holding {
            gesture.flags_changed(63, Flags::Function, Some(SpeechKey::Function), None);
            gesture.start_hold();
        }
        for key in [0, 36, 48, 15] {
            assert_eq!(
                gesture.active_event(holding, key, NSEventType::KeyDown, Flags::empty(), false),
                if holding {
                    None
                } else {
                    Some(SpeechAction::Finish)
                }
            );
        }
        assert_eq!(
            gesture.active_event(holding, 0, NSEventType::KeyDown, Flags::empty(), true),
            None
        );
        assert_eq!(
            gesture.active_event(holding, 53, NSEventType::KeyDown, Flags::empty(), false),
            Some(SpeechAction::Cancel)
        );
        let right = Flags::from_bits_retain(Flags::Option.0 | 0x40);
        assert_eq!(
            gesture.active_event(holding, 61, NSEventType::FlagsChanged, right, false),
            if holding {
                None
            } else {
                Some(SpeechAction::Finish)
            }
        );
        assert_eq!(
            gesture.active_event(
                holding,
                61,
                NSEventType::FlagsChanged,
                Flags::empty(),
                false
            ),
            None
        );
        if holding {
            assert_eq!(
                gesture.active_event(true, 63, NSEventType::FlagsChanged, Flags::empty(), false),
                Some(SpeechAction::Finish)
            );
        } else {
            assert!(!gesture.start_hold());
        }
    }
}

#[test]
fn releasing_a_required_combo_modifier_finishes_the_hold_once() {
    let mut gesture = SpeechGesture::default();
    gesture.begin_combo_hold(15, Modifiers::CONTROL);
    gesture.start_hold();
    assert_eq!(
        gesture.active_event(true, 59, NSEventType::FlagsChanged, Flags::empty(), false),
        Some(SpeechAction::Finish)
    );
    assert_eq!(
        gesture.active_event(true, 15, NSEventType::KeyUp, Flags::empty(), false),
        None
    );
}
