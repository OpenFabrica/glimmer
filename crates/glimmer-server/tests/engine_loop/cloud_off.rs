//! 按应用关云端（`[apps] cloud_off`）：焦点所在应用在名单里时 Engine 不发云端，换会话跟着变。

use crate::support::*;

/// 名单里只有微信的配置。
fn config() -> RouterConfig {
    let mut apps = AppsConfig::with_english_candidates_off(&[]);
    apps.cloud_off = vec!["WeChat.exe".to_owned()];
    RouterConfig {
        apps,
        ..RouterConfig::default()
    }
}

#[test]
fn listed_app_blocks_the_cloud_once_it_has_focus() {
    let mut router = router_in(config(), Some("wechat.exe".to_owned()));
    press(&mut router, letter('k'));
    assert!(router.engine_mut().is_cloud_blocked());
}

#[test]
fn block_follows_focus_between_sessions() {
    let mut router = router_in(config(), Some("notepad.exe".to_owned()));
    press(&mut router, letter('k'));
    assert!(!router.engine_mut().is_cloud_blocked());

    let other = SessionId(2);
    router.handle(ClientMessage::OpenSession {
        session: other,
        app: Some("WeChat.exe".to_owned()),
        protocol: PROTOCOL_VERSION,
    });
    router.handle(ClientMessage::Key {
        session: other,
        event: letter('k'),
    });
    assert!(router.engine_mut().is_cloud_blocked());

    press(&mut router, letter('k'));
    assert!(!router.engine_mut().is_cloud_blocked());
}

#[test]
fn session_without_an_app_name_is_not_blocked() {
    let mut router = router_in(config(), None);
    press(&mut router, letter('k'));
    assert!(!router.engine_mut().is_cloud_blocked());
}
