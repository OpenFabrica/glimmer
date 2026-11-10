//! 语音预览的呈现与生命周期；不把服务端结果当作拼音候选学习。

mod job;
mod monitor;
mod phase;
mod update;

pub use update::VoiceUpdate;

pub use job::VoiceJob;
pub use monitor::VoiceMonitor;
pub use phase::VoicePhase;

use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_foundation::NSRect;

use super::Host;
use crate::imk::secure_input;

impl Host {
    pub fn begin_voice(&mut self, anchor: NSRect, client: Retained<AnyObject>, holding: bool) {
        self.end_translation();
        self.dismiss_next_word("语音输入");
        self.cancel_prediction();
        self.clear_notice();
        self.anchor = anchor;
        let mtm = MainThreadMarker::new().expect("Host 在主线程");
        match VoiceJob::start(self.settings.config().speech.clone(), mtm, client, holding) {
            Ok(job) => {
                tracing::info!("开始语音输入");
                self.voice = Some(job);
                self.voice_monitor = Some(VoiceMonitor::start(mtm));
                self.render_voice();
            }
            Err(message) => self.show_notice(&message, anchor),
        }
    }

    /// 调用方在 Host 借用之外清除行内草稿，避免 IMK IPC 重入。
    pub fn cancel_voice(&mut self) -> Option<VoiceUpdate> {
        let job = self.voice.take();
        self.voice_monitor = None;
        if let Some(job) = job {
            tracing::info!("结束语音输入并释放录音");
            self.window.hide();
            return job.displayed.then_some(VoiceUpdate {
                client: job.client.clone(),
                text: String::new(),
                finished: false,
            });
        }
        None
    }

    pub fn finish_voice(&mut self) -> Option<VoiceUpdate> {
        tracing::info!("语音请求停录与定稿");
        if let Some(Err(message)) = self.voice.as_mut().map(VoiceJob::finish) {
            let update = self.cancel_voice();
            self.show_notice(&message, self.anchor);
            return update;
        }
        self.render_voice();
        None
    }

    pub fn poll_voice(&mut self) -> Option<VoiceUpdate> {
        if secure_input::enabled() || !self.settings.config().speech.enabled {
            return self.cancel_voice();
        }
        match self.voice.as_mut().map(VoiceJob::poll) {
            Some(Err(message)) => {
                tracing::warn!(%message, "语音输入失败");
                let update = self.cancel_voice();
                self.show_notice(&message, self.anchor);
                update
            }
            Some(Ok(true)) => {
                let job = self.voice.as_mut()?;
                let finished = job.phase == VoicePhase::Ready;
                let update = VoiceUpdate {
                    client: job.client.clone(),
                    text: job.text.clone(),
                    finished,
                };
                if !finished && job.text.is_empty() {
                    self.render_voice();
                    return None;
                }
                job.displayed = !job.text.is_empty();
                if finished {
                    // 先移除任务再 IPC，同一最终结果只会上屏一次。
                    self.voice = None;
                    self.voice_monitor = None;
                    self.window.hide();
                    self.engine.break_chain();
                    tracing::info!(chars = update.text.chars().count(), "语音文字自动上屏");
                } else {
                    self.render_voice();
                }
                Some(update)
            }
            Some(Ok(false)) => {
                self.render_voice();
                None
            }
            _ => None,
        }
    }

    fn render_voice(&mut self) {
        self.window.hide();
        let Some(job) = &mut self.voice else {
            return;
        };
        let (title, hint, level) = match job.phase {
            VoicePhase::Starting => ("正在准备麦克风…", "Esc 取消".to_owned(), 0.0),
            VoicePhase::Recording => {
                let hint = if job.holding {
                    format!(
                        "松开 {} 结束 · Esc 取消",
                        self.settings.config().shortcut.speech_hold.label()
                    )
                } else {
                    "按任意键结束 · Esc 取消".to_owned()
                };
                ("正在聆听", hint, job.meter.level())
            }
            VoicePhase::Finishing => ("正在识别…", "Esc 取消".to_owned(), 0.0),
            VoicePhase::Ready => return,
        };
        if let Err(error) = job.hud.show(title, &hint, level, self.anchor) {
            tracing::warn!(%error,"语音提示框渲染失败");
        }
    }
}

/// 所有取消入口共用，在 Host 的借用结束后清理原客户端的行内草稿。
pub fn cancel_voice() {
    if let Some(update) = super::with(Host::cancel_voice).flatten() {
        update.apply();
    }
}

pub fn finish_voice() {
    if let Some(update) = super::with(Host::finish_voice).flatten() {
        update.apply();
    }
}
