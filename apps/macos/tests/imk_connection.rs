//! 用本机 IMK 客户端的真实查找规则校验服务端连接名；私有查询仅用于测试，不进入产品。

#[path = "../src/app/bundle.rs"]
#[allow(dead_code)]
mod bundle;

use objc2::{ClassType, msg_send, sel};
use objc2_foundation::{NSBundle, NSString};
use objc2_input_method_kit::IMKServer;

#[test]
fn server_connection_matches_system_lookup() {
    // 老系统没有这个诊断接口时保留 plist 结构测试，不把私有接口带入产品。
    if !IMKServer::class().responds_to(sel!(connectionNameFor:)) {
        eprintln!("本系统无 connectionNameFor:，跳过 IMK 客户端查询");
        return;
    }
    let path = std::env::temp_dir().join(format!("glimmer-imk-test-{}.app", std::process::id()));
    std::fs::create_dir_all(path.join("Contents")).unwrap();
    std::fs::copy(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("Info.plist"),
        path.join("Contents/Info.plist"),
    )
    .unwrap();
    let installed = NSBundle::bundleWithPath(&NSString::from_str(path.to_str().unwrap()))
        .expect("加载测试 bundle");
    // SAFETY: 本机 IMK 方法签名为 +connectionNameFor:(NSBundle *) -> NSString *，仅查询名称。
    let resolved: Option<objc2::rc::Retained<NSString>> =
        unsafe { msg_send![IMKServer::class(), connectionNameFor: &*installed] };
    let identifier = installed.bundleIdentifier().unwrap().to_string();
    let expected = format!("{identifier}.Connection");
    let local = bundle::BundleInfo::from_bundle(&installed);
    std::fs::remove_dir_all(&path).unwrap();
    assert_eq!(
        resolved.as_ref().map(|s| s.to_string()),
        Some(expected.clone())
    );
    assert_eq!(local.connection_name, expected);
}
