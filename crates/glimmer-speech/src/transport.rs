//! 豆包私有 ASR 的实验适配；网络、鉴权与 Protobuf 不进入输入引擎或平台壳。

use std::{sync::mpsc::Sender, time::Duration};

use futures_util::{SinkExt, StreamExt};
use serde_json::json;
use tokio::sync::mpsc::{Receiver, UnboundedReceiver};
use tokio::time::{Instant, timeout};
use tokio_tungstenite::{
    connect_async,
    tungstenite::{Message, client::IntoClientRequest},
};
use url::Url;

use crate::{
    SpeechError, SpeechEvent, SpeechOptions,
    auth::Auth,
    command::Command,
    protocol::{self, Response},
    transcript::Transcript,
};

const SUCCESS: u64 = 20_000_000;

pub(crate) async fn run(
    config: SpeechOptions,
    auth: Auth,
    mut audio: Receiver<Vec<u8>>,
    mut control: UnboundedReceiver<Command>,
    events: &Sender<SpeechEvent>,
) -> Result<(), SpeechError> {
    let mut url = Url::parse(&config.endpoint).map_err(|_| SpeechError::Configuration)?;
    if url.scheme() != "wss"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(SpeechError::Configuration);
    }
    for (name, value) in &auth.query {
        url.query_pairs_mut().append_pair(name, value);
    }
    let mut request = url
        .as_str()
        .into_client_request()
        .map_err(|_| SpeechError::Configuration)?;
    for (name, value) in [("proto-version", "v2"), ("sdk-version", "2")]
        .into_iter()
        .chain(auth.headers.iter().map(|(k, v)| (k.as_str(), v.as_str())))
    {
        request.headers_mut().insert(
            name.parse::<tokio_tungstenite::tungstenite::http::HeaderName>()
                .map_err(|_| SpeechError::Credentials)?,
            value.parse().map_err(|_| SpeechError::Credentials)?,
        );
    }
    let connection = timeout(Duration::from_secs(10), connect_async(request));
    tokio::pin!(connection);
    let mut finish_requested = false;
    let (mut socket, _) = loop {
        tokio::select! {
            connected = &mut connection => break connected.map_err(|_| SpeechError::Timeout)?.map_err(|_| SpeechError::Connection)?,
            command = control.recv() => match command {
                Some(Command::Finish) => finish_requested = true,
                Some(Command::Cancel) | None => return Ok(()),
            },
        }
    };
    let task = uuid::Uuid::new_v4().to_string();
    let make = |event: &str, payload: &[u8], pcm: &[u8]| {
        Message::Binary(protocol::request(event, &task, &auth.app_key, payload, pcm).into())
    };
    timeout(
        Duration::from_secs(5),
        socket.send(make("StartTask", &[], &[])),
    )
    .await
    .map_err(|_| SpeechError::Timeout)?
    .map_err(|_| SpeechError::Connection)?;
    let mut transcript = Transcript::default();
    let mut ready = false;
    let mut finishing = false;
    let mut deadline = Instant::now() + Duration::from_secs(10);
    loop {
        tokio::select! {
            biased;
            command = control.recv() => match command {
                Some(Command::Finish) => finish_requested = true,
                Some(Command::Cancel) | None => { let _ = socket.close(None).await; return Ok(()); },
            },
            _ = tokio::time::sleep_until(deadline) => return Err(SpeechError::Timeout),
            incoming = socket.next() => {
                let incoming = incoming.ok_or(SpeechError::Connection)?.map_err(|_| SpeechError::Connection)?;
                let Message::Binary(data) = incoming else {
                    if matches!(incoming, Message::Close(_)) { return Err(SpeechError::Connection); }
                    continue;
                };
                let response = Response::decode(&data)?;
                if !response.task.is_empty() && response.task != task { continue; }
                if response.code != SUCCESS || matches!(response.event.as_str(), "SessionFailed" | "TaskFailed") {
                    return Err(SpeechError::Rejected(response.code));
                }
                match response.event.as_str() {
                    "TaskStarted" => {
                        let payload = auth.session_payload.clone().unwrap_or_else(|| json!({
                            "audio_config": {"format":"pcm", "sample_rate":16000, "channel":1},
                            "asr_params": {"enable_asr_twopass":true},
                        }));
                        let payload = serde_json::to_vec(&payload).map_err(|_| SpeechError::Configuration)?;
                        socket.send(make("StartSession", &payload, &[])).await.map_err(|_| SpeechError::Connection)?;
                    },
                    "SessionStarted" => {
                        ready = true;
                        deadline = Instant::now() + Duration::from_secs(60);
                        let _ = events.send(SpeechEvent::Connected);
                    },
                    "SessionFinished" => {
                        let text = transcript.text();
                        if text.is_empty() { return Err(SpeechError::Empty); }
                        let _ = events.send(SpeechEvent::Final(text));
                        let _ = socket.send(make("FinishTask", &[], &[])).await;
                        let _ = socket.close(None).await;
                        return Ok(());
                    },
                    _ => if let Some(text) = transcript.update(&response.payload)? { let _ = events.send(SpeechEvent::Partial(text)); },
                }
            },
            pcm = audio.recv(), if ready && !finishing => {
                if let Some(pcm) = pcm {
                    timeout(Duration::from_secs(5), socket.send(make("TaskRequest", &[], &pcm))).await.map_err(|_| SpeechError::Timeout)?.map_err(|_| SpeechError::Connection)?;
                }
            },
        }
        if ready && finish_requested && !finishing {
            while let Ok(pcm) = audio.try_recv() {
                timeout(
                    Duration::from_secs(5),
                    socket.send(make("TaskRequest", &[], &pcm)),
                )
                .await
                .map_err(|_| SpeechError::Timeout)?
                .map_err(|_| SpeechError::Connection)?;
            }
            socket
                .send(make("FinishSession", &[], &[]))
                .await
                .map_err(|_| SpeechError::Connection)?;
            finishing = true;
            deadline = Instant::now() + Duration::from_secs(15);
        }
    }
}
