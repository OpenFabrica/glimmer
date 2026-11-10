//! 语音配置的纯数据定义，不将网络或音频依赖带进其他平台壳。

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SpeechConfig {
    /// 缺省关闭；仅 macOS 目前接入录音。
    pub enabled: bool,

    /// 实验后端的地址。
    pub endpoint: String,

    /// 本机私有凭证 JSON 文件的绝对路径。
    pub auth_file: String,
}

impl Default for SpeechConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            endpoint: "wss://frontier-audio-ime-ws.doubao.com/ocean/api/v1/ws".to_owned(),
            auth_file: String::new(),
        }
    }
}
