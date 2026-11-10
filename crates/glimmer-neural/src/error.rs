use std::path::PathBuf;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum NeuralError {
    #[error("io error reading {path}: {source}")]
    Io {
        /// 出错的文件。
        path: PathBuf,

        /// 底层错误。
        source: std::io::Error,
    },

    #[error("bad json in {path}: {source}")]
    Json {
        /// 出错的文件。
        path: PathBuf,

        /// 底层错误。
        source: serde_json::Error,
    },

    #[error("no model in {0}: neither a .qjm file nor model.safetensors")]
    NotFound(PathBuf),

    #[error("bad .qjm container: {0}")]
    Format(#[from] glimmer_format::FormatError),

    #[error("model error: {0}")]
    Candle(#[from] candle_core::Error),

    #[error("corrupt model: {0}")]
    Corrupt(&'static str),

    #[error("model format {found} is not supported (this build reads up to {supported})")]
    UnsupportedFormat {
        /// 文件里写的结构版本。
        found: u32,

        /// 这份代码认得的最高版本。
        supported: u32,
    },
}
