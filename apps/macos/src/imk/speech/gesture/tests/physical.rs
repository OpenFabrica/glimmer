//! 物理按键与 IMK 标志兼容性。

use crate::imk::speech::{SpeechAction, SpeechGesture};
use glimmer_platform::SpeechKey;
use objc2_app_kit::NSEventModifierFlags as Flags;

#[test]
fn hold_releases_once_and_toggle_does_not_retrigger_on_duplicate_release() {
    let mut gesture = SpeechGesture::default();
    let hold = Some(SpeechKey::Function);
    let toggle = Some(SpeechKey::RightOption);
    assert_eq!(
        gesture.flags_changed(63, Flags::Function, hold, toggle),
        Some(SpeechAction::StartHold)
    );
    assert_eq!(
        gesture.flags_changed(63, Flags::Function, hold, toggle),
        None
    );
    assert!(gesture.start_hold());
    assert_eq!(
        gesture.flags_changed(63, Flags::empty(), hold, toggle),
        Some(SpeechAction::Finish)
    );
    assert_eq!(
        gesture.flags_changed(63, Flags::empty(), hold, toggle),
        None
    );
    let right = Flags::from_bits_retain(Flags::Option.0 | 0x40);
    assert_eq!(gesture.flags_changed(61, right, hold, toggle), None);
    assert_eq!(
        gesture.flags_changed(61, Flags::empty(), hold, toggle),
        Some(SpeechAction::Toggle)
    );
    assert_eq!(
        gesture.flags_changed(61, Flags::empty(), hold, toggle),
        None
    );
}

#[test]
fn option_chords_and_focus_changes_do_not_start_voice() {
    let mut gesture = SpeechGesture::default();
    let toggle = Some(SpeechKey::RightOption);
    let right = Flags::from_bits_retain(Flags::Option.0 | 0x40);
    gesture.flags_changed(61, right, None, toggle);
    gesture.key_down();
    assert_eq!(
        gesture.flags_changed(61, Flags::empty(), None, toggle),
        None
    );
    gesture.flags_changed(61, right, None, toggle);
    gesture.reset();
    assert_eq!(
        gesture.flags_changed(61, Flags::empty(), None, toggle),
        None
    );
    assert_eq!(gesture.flags_changed(58, Flags::Option, None, toggle), None);
    assert_eq!(gesture.flags_changed(61, Flags::Option, None, toggle), None);
}

#[test]
fn short_fn_taps_and_function_chords_do_not_record() {
    let mut gesture = SpeechGesture::default();
    let hold = Some(SpeechKey::Function);
    gesture.flags_changed(63, Flags::Function, hold, None);
    assert_eq!(gesture.flags_changed(63, Flags::empty(), hold, None), None);
    assert!(!gesture.start_hold());
    gesture.flags_changed(63, Flags::Function, hold, None);
    gesture.key_down();
    assert!(!gesture.start_hold());
}

#[test]
fn right_option_without_device_flags_starts_on_release() {
    let mut gesture = SpeechGesture::default();
    for _ in 0..2 {
        assert_eq!(
            gesture.flags_changed(61, Flags::Option, None, Some(SpeechKey::RightOption)),
            None
        );
    }
    assert_eq!(
        gesture.flags_changed(61, Flags::empty(), None, Some(SpeechKey::RightOption)),
        Some(SpeechAction::Toggle)
    );
    assert_eq!(
        gesture.flags_changed(61, Flags::empty(), None, Some(SpeechKey::RightOption)),
        None
    );
}
#[test]
fn left_option_and_overlapping_options_never_start_voice() {
    let mut gesture = SpeechGesture::default();
    let toggle = Some(SpeechKey::RightOption);
    let left = Flags::from_bits_retain(Flags::Option.0 | 0x20);
    let both = Flags::from_bits_retain(Flags::Option.0 | 0x60);
    for (key, flags) in [(58, left), (61, both), (61, left), (58, Flags::empty())] {
        assert_eq!(gesture.flags_changed(key, flags, None, toggle), None);
    }
    assert_eq!(gesture.flags_changed(58, Flags::Option, None, toggle), None);
    assert_eq!(
        gesture.flags_changed(58, Flags::empty(), None, toggle),
        None
    );
}
