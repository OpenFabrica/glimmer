//! 用与输入法相同的 Rust 会话验证短 PCM 文件；不访问麦克风、不读其他应用文本。

use std::time::{Duration, Instant};

use glimmer_speech::{SpeechEvent, SpeechOptions, SpeechSession};

fn main() {
    if let Err(message) = run() {
        eprintln!("{message}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let auth_file = args
        .next()
        .ok_or("用法：transcribe <凭证文件绝对路径> <16kHz 单声道 PCM16 文件>")?;
    let path = args.next().ok_or("缺少 PCM 文件")?;
    let pcm = std::fs::read(path).map_err(|_| "无法读取 PCM 文件")?;
    if pcm.is_empty() || pcm.len() > 30 * 32000 || !pcm.len().is_multiple_of(2) {
        return Err("PCM 必须非空、不超过 30 秒且是完整的 16 位样本".to_owned());
    }
    let mut session = SpeechSession::start(SpeechOptions {
        auth_file,
        ..SpeechOptions::default()
    })
    .map_err(|e| e.message())?;
    let started = Instant::now();
    let mut ready = false;
    while started.elapsed() < Duration::from_secs(12) && !ready {
        if let Some(event) = session.poll() {
            match event {
                SpeechEvent::Connected => ready = true,
                SpeechEvent::Failed(error) => return Err(error.message()),
                _ => {}
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    if !ready {
        return Err("连接超时".to_owned());
    }
    let audio_started = Instant::now();
    let mut first = None;
    for chunk in pcm.chunks(640) {
        session.push_audio(chunk).map_err(|e| e.message())?;
        while let Some(event) = session.poll() {
            match event {
                SpeechEvent::Partial(text) if !text.is_empty() => {
                    first.get_or_insert(audio_started.elapsed().as_millis());
                }
                SpeechEvent::Failed(error) => return Err(error.message()),
                _ => {}
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    session.finish();
    let stopped = Instant::now();
    while stopped.elapsed() < Duration::from_secs(16) {
        while let Some(event) = session.poll() {
            match event {
                SpeechEvent::Final(text) => {
                    println!(
                        "首文本 {} ms；停录至定稿 {} ms\n{text}",
                        first.unwrap_or(0),
                        stopped.elapsed().as_millis()
                    );
                    return Ok(());
                }
                SpeechEvent::Failed(error) => return Err(error.message()),
                _ => {}
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Err("等待定稿超时".to_owned())
}
