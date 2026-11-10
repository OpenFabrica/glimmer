//! 语音触发键：支持物理 Fn、右 Option、组合键和关闭，兼容早期 speech 组合键配置。

use super::KeyCombo;
use serde::{Deserialize, Serialize};
use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum SpeechKey {
    Disabled,

    Function,

    RightOption,

    Combo(KeyCombo),
}

impl SpeechKey {
    pub fn key_string(self) -> String {
        match self {
            Self::Disabled => "none".to_owned(),
            Self::Function => "fn".to_owned(),
            Self::RightOption => "right_option".to_owned(),
            Self::Combo(combo) => combo.key_string(),
        }
    }

    pub fn label(self) -> String {
        match self {
            Self::Disabled => "未设置".to_owned(),
            Self::Function => "Fn".to_owned(),
            Self::RightOption => "右 ⌥".to_owned(),
            Self::Combo(combo) => combo.label(),
        }
    }

    pub fn combo(self) -> Option<KeyCombo> {
        if let Self::Combo(combo) = self {
            Some(combo)
        } else {
            None
        }
    }
}

impl FromStr for SpeechKey {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        match text.trim().to_ascii_lowercase().as_str() {
            "none" => Ok(Self::Disabled),
            "fn" => Ok(Self::Function),
            "right_option" => Ok(Self::RightOption),
            _ => text.parse().map(Self::Combo),
        }
    }
}

impl TryFrom<String> for SpeechKey {
    type Error = String;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        text.parse()
    }
}

impl From<SpeechKey> for String {
    fn from(value: SpeechKey) -> Self {
        value.key_string()
    }
}
