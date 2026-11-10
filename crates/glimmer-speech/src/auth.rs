//! 本机测试会话的凭证边界；不实现 Debug，也不向日志透传内容。

use std::{collections::BTreeMap, path::Path};

use serde::Deserialize;
use serde_json::Value;

use crate::{SpeechError, SpeechOptions};

#[derive(Deserialize)]
pub(crate) struct Auth {
    pub app_key: String,

    #[serde(default)]
    pub headers: BTreeMap<String, String>,

    #[serde(default)]
    pub query: BTreeMap<String, String>,

    #[serde(default)]
    pub session_payload: Option<Value>,
}

impl Auth {
    pub fn load(config: &SpeechOptions) -> Result<Self, SpeechError> {
        let path = Path::new(&config.auth_file);
        if !path.is_absolute() {
            return Err(SpeechError::Configuration);
        }
        let meta = std::fs::metadata(path).map_err(|_| SpeechError::Credentials)?;
        if meta.len() > 64 * 1024 || !meta.is_file() {
            return Err(SpeechError::Credentials);
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if meta.permissions().mode() & 0o077 != 0 {
                return Err(SpeechError::Credentials);
            }
        }
        let source = std::fs::read(path).map_err(|_| SpeechError::Credentials)?;
        let result: Self = serde_json::from_slice(&source).map_err(|_| SpeechError::Credentials)?;
        if result.app_key.is_empty() {
            return Err(SpeechError::Credentials);
        }
        Ok(result)
    }
}
