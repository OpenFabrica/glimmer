//! 录音壳与网络工人的异步边界；丢弃会话即取消，不等待网络线程。

use std::sync::mpsc::{self, Receiver, TryRecvError};

use tokio::sync::mpsc::{Sender, UnboundedSender};

use crate::{SpeechError, SpeechEvent, SpeechOptions, auth::Auth, command::Command, transport};

pub struct SpeechSession {
    audio: Sender<Vec<u8>>,

    control: UnboundedSender<Command>,

    events: Receiver<SpeechEvent>,

    terminal: bool,
}

impl SpeechSession {
    /// 启动后台连接。录音回调调用 push_audio，主线程轮询 poll；取消与所有错误都不会上屏文本。
    pub fn start(config: SpeechOptions) -> Result<Self, SpeechError> {
        if config.auth_file.is_empty() {
            return Err(SpeechError::Configuration);
        }
        let auth = Auth::load(&config)?;
        let (audio, audio_rx) = tokio::sync::mpsc::channel(256);
        let (control, control_rx) = tokio::sync::mpsc::unbounded_channel();
        let (events_tx, events) = mpsc::channel();
        std::thread::Builder::new()
            .name("glimmer-speech".to_owned())
            .spawn(move || {
                let result = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(|_| SpeechError::Connection)
                    .and_then(|runtime| {
                        runtime.block_on(transport::run(
                            config, auth, audio_rx, control_rx, &events_tx,
                        ))
                    });
                if let Err(error) = result {
                    let _ = events_tx.send(SpeechEvent::Failed(error));
                }
            })
            .map_err(|_| SpeechError::Connection)?;
        Ok(Self {
            audio,
            control,
            events,
            terminal: false,
        })
    }

    /// 非阻塞送入 16 kHz 单声道 PCM16；队列溢出或关闭报错，由壳停止录音。
    pub fn push_audio(&self, pcm: &[u8]) -> Result<(), SpeechError> {
        if pcm.is_empty() || !pcm.len().is_multiple_of(2) || pcm.len() > 64 * 1024 {
            return Err(SpeechError::AudioQueue);
        }
        self.audio
            .try_send(pcm.to_vec())
            .map_err(|_| SpeechError::AudioQueue)
    }

    /// 先由壳停止麦克风，再请求定稿；已排队的音频会在 FinishSession 前发送。
    pub fn finish(&self) {
        let _ = self.control.send(Command::Finish);
    }

    pub fn poll(&mut self) -> Option<SpeechEvent> {
        if self.terminal {
            return None;
        }
        match self.events.try_recv() {
            Ok(event) => {
                self.terminal = matches!(event, SpeechEvent::Final(_) | SpeechEvent::Failed(_));
                Some(event)
            }
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                self.terminal = true;
                Some(SpeechEvent::Failed(SpeechError::Connection))
            }
        }
    }
}

impl Drop for SpeechSession {
    fn drop(&mut self) {
        let _ = self.control.send(Command::Cancel);
    }
}
