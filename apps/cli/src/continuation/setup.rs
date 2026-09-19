use std::path::PathBuf;

use glimmer_lm::BigramModel;
use glimmer_neural::CharScorer;
use glimmer_predict::CloudContinuer;

use crate::args::Args;
use crate::error::CliError;

/// 续写评测要用的东西：哪几种办法能跑，取决于本机有没有产品数据、模型，和给没给 `--predict`。
pub struct Setup {
    /// 静态词级 bigram（`data/generated/lm.qj`）；没有就只用个人表。
    pub model: Option<BigramModel>,

    /// 本地字级模型（`--neural`，缺省 `data/model`）；没有就不跑这一档。
    pub scorer: Option<CharScorer>,

    /// 云端；只有给了 `--predict` 才有。
    pub cloud: Option<CloudContinuer>,

    /// 云端抽多少个预测点。
    pub sample: usize,
}

impl Setup {
    /// 按命令行装配。数据文件缺了只是少跑一档；`--predict` 给了但密钥没配是错误（不能悄悄不跑）。
    pub fn from_args(args: &Args) -> Result<Self, CliError> {
        let packed = PathBuf::from("data/generated/lm.qj");
        let model = if packed.is_file() {
            Some(BigramModel::from_path(&packed)?)
        } else {
            tracing::warn!(path = %packed.display(), "没有静态 bigram，基线只用个人表");
            None
        };
        let neural = args
            .neural
            .clone()
            .unwrap_or_else(|| PathBuf::from("data/model"));
        let scorer = if neural.exists() {
            Some(CharScorer::load(&neural)?)
        } else {
            tracing::warn!(path = %neural.display(), "没有本地字级模型，不跑这一档");
            None
        };
        let cloud = if args.predict {
            let config = crate::load_config(args)?;
            Some(CloudContinuer::new(&config.predict)?)
        } else {
            None
        };
        Ok(Self {
            model,
            scorer,
            cloud,
            sample: args.continue_sample,
        })
    }
}
