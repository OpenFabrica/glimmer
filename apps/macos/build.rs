//! 编译录音的 Objective-C 薄桥；不把平台 SDK 引入语音会话 crate。

fn main() {
    println!("cargo:rerun-if-changed=src/voice/capture.m");
    cc::Build::new()
        .file("src/voice/capture.m")
        .flag("-fobjc-arc")
        .compile("glimmer_audio");
    println!("cargo:rustc-link-lib=framework=AVFoundation");
    println!("cargo:rustc-link-lib=framework=Foundation");
}
