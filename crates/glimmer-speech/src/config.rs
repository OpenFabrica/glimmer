//! 语音配置；凭证留在用户私有文件，不进入可打印的配置值。

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SpeechOptions {
    /// 已验证的豆包 1010005 WebSocket 后端；只接受 wss。
    pub endpoint: String,

    /// 含 app_key、headers、query 的私有 JSON 文件绝对路径。
    pub auth_file: String,
}

impl Default for SpeechOptions {
    fn default() -> Self {
        Self {
            endpoint: "wss://frontier-audio-ime-ws.doubao.com/ocean/api/v1/ws".to_owned(),
            auth_file: String::new(),
        }
    }
}
