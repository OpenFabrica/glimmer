//! 一次语音输入的资源所有权；放弃预览即释放录音与网络会话。

use glimmer_speech::{SpeechEvent, SpeechOptions, SpeechSession};
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;

use crate::voice::{AudioMeter, Capture, CaptureEvent, VoiceHud};

use super::phase::VoicePhase;

pub struct VoiceJob {
    pub client: Retained<AnyObject>,

    pub holding: bool,

    pub displayed: bool,

    pub hud: VoiceHud,

    pub meter: AudioMeter,

    capture: Option<Capture>,

    session: SpeechSession,

    pub phase: VoicePhase,

    pub text: String,
}

impl VoiceJob {
    pub fn start(
        config: glimmer_platform::SpeechConfig,
        mtm: MainThreadMarker,
        client: Retained<AnyObject>,
        holding: bool,
    ) -> Result<Self, String> {
        let session = SpeechSession::start(SpeechOptions {
            endpoint: config.endpoint,
            auth_file: config.auth_file,
        })
        .map_err(|e| e.message())?;
        let hud = VoiceHud::new(mtm).map_err(|error| {
            tracing::warn!(%error, "无法创建语音提示框");
            "无法创建语音提示框".to_owned()
        })?;
        let capture = Capture::start(mtm).ok_or("无法创建录音会话")?;
        Ok(Self {
            client,
            holding,
            displayed: false,
            hud,
            meter: AudioMeter::default(),
            capture: Some(capture),
            session,
            phase: VoicePhase::Starting,
            text: String::new(),
        })
    }

    /// 停录后排空最后一批 PCM，再要求服务端定稿。
    pub fn finish(&mut self) -> Result<(), String> {
        if matches!(self.phase, VoicePhase::Finishing | VoicePhase::Ready) {
            return Ok(());
        }
        if let Some(mut capture) = self.capture.take() {
            capture.stop();
            while let Some(event) = capture.poll() {
                if let CaptureEvent::Pcm(pcm) = event {
                    self.session.push_audio(&pcm).map_err(|e| e.message())?;
                }
            }
        }
        self.session.finish();
        self.phase = VoicePhase::Finishing;
        Ok(())
    }

    pub fn poll(&mut self) -> Result<bool, String> {
        let mut changed = false;
        while let Some(event) = self.session.poll() {
            match event {
                SpeechEvent::Connected => {}
                SpeechEvent::Partial(text) => {
                    self.text = text;
                    changed = true;
                }
                SpeechEvent::Final(text) => {
                    tracing::info!(chars = text.chars().count(), "语音识别已定稿");
                    self.capture = None;
                    self.text = text;
                    self.phase = VoicePhase::Ready;
                    changed = true;
                }
                SpeechEvent::Failed(error) => return Err(error.message()),
            }
        }
        // 先消费服务端错误，再送音频，避免把会话过期误报为音频队列关闭。
        while let Some(event) = self.capture.as_ref().and_then(Capture::poll) {
            match event {
                CaptureEvent::Started => {
                    self.phase = VoicePhase::Recording;
                    changed = true;
                }
                CaptureEvent::Pcm(pcm) => {
                    self.meter.update(&pcm);
                    self.session.push_audio(&pcm).map_err(|e| e.message())?;
                }
                CaptureEvent::Failed(message) => return Err(message),
            }
        }
        Ok(changed)
    }
}
