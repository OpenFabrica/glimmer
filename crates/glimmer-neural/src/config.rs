use std::path::Path;

use serde::Deserialize;

use crate::NeuralError;

/// 这份推理代码认得的最高模型结构版本。1 是 GPT-2 风格的字级 decoder（`config.json` 里没写 `format` 的都是它）。
/// 结构改到旧代码跑不了时（换归一化、换位置编码、张量改名）训练侧把 `format` 加一，这里跟着加并保留旧版本的加载分支。
pub const MODEL_FORMAT: u32 = 1;

/// 没写 `format` 的 `config.json`：版本号引入之前导出的，都是第 1 版结构。
fn first_format() -> u32 {
    1
}

/// 模型结构，来自导出目录的 `config.json`（训练脚本 `common.py::ModelConfig` 原样写出）。
#[derive(Debug, Clone, Deserialize)]
pub struct ModelConfig {
    /// 模型结构版本，见 [`MODEL_FORMAT`]；缺省 1。
    #[serde(default = "first_format")]
    pub format: u32,

    /// 字表大小。
    pub vocab_size: usize,

    /// 层数。
    pub n_layer: usize,

    /// 隐层宽度。
    pub n_embd: usize,

    /// 注意力头数。
    pub n_head: usize,

    /// 最长上下文（token 数），位置嵌入的行数。
    pub context: usize,
}

impl ModelConfig {
    /// 解析 `config.json` 的正文；`path` 只用来报错。
    pub(crate) fn from_json(text: &str, path: &Path) -> Result<Self, NeuralError> {
        let config: Self = serde_json::from_str(text).map_err(|source| NeuralError::Json {
            path: path.to_owned(),
            source,
        })?;
        // 比这份代码新的结构硬加载只会报缺张量或算出错的分数：在这里就说清楚是版本不对
        if !(1..=MODEL_FORMAT).contains(&config.format) {
            return Err(NeuralError::UnsupportedFormat {
                found: config.format,
                supported: MODEL_FORMAT,
            });
        }
        Ok(config)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BODY: &str = r#""vocab_size": 8, "n_layer": 1, "n_embd": 4, "n_head": 1, "context": 16"#;

    fn parse(text: &str) -> Result<ModelConfig, NeuralError> {
        ModelConfig::from_json(text, Path::new("config.json"))
    }

    #[test]
    fn missing_format_is_the_first_version() {
        assert_eq!(parse(&format!("{{{BODY}}}")).unwrap().format, 1);
    }

    #[test]
    fn newer_or_zero_format_is_refused_with_both_numbers() {
        let newer = MODEL_FORMAT + 1;
        let error = parse(&format!(r#"{{"format": {newer}, {BODY}}}"#)).unwrap_err();
        assert!(
            matches!(error, NeuralError::UnsupportedFormat { found, supported }
                if found == newer && supported == MODEL_FORMAT),
            "{error}"
        );
        assert!(matches!(
            parse(&format!(r#"{{"format": 0, {BODY}}}"#)),
            Err(NeuralError::UnsupportedFormat { found: 0, .. })
        ));
    }
}
