//! 无录音、无网络的语音浮层预览入口，供真实窗口检查。

use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
use objc2_foundation::NSRect;

use super::VoiceHud;

pub fn preview_main() {
    let mtm = MainThreadMarker::new().expect("预览在主线程");
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    let phase = std::env::args()
        .skip_while(|arg| arg != "--voice-hud-preview")
        .nth(1)
        .unwrap_or_default();
    let (title, hint, level) = match phase.as_str() {
        "starting" => ("正在准备麦克风…", "Esc 取消", 0.0),
        "finishing" => ("正在识别…", "Esc 取消", 0.0),
        "toggle" => ("正在聆听", "按任意键结束 · Esc 取消", 0.5),
        _ => ("正在聆听", "松开 Fn 结束 · Esc 取消", 0.5),
    };
    let mut hud = VoiceHud::new(mtm).expect("创建预览浮层");
    hud.show(title, hint, level, NSRect::ZERO)
        .expect("渲染预览浮层");
    app.run();
    drop(hud);
}
