//! 无拼音续写：只给光标前文，让云端猜接下来要打的字，一次要几条。
//!
//! 只有续写评测（`glimmer-cli --eval-continue --predict`）在用，输入法不走这里：
//! 上屏之后不联想是产品决定（`docs/design/architecture.md`），这里是量这件事值不值得做的尺子。
//! 同步调用、一次一个请求，调用方自己数请求数。

mod cloud_continuer;
mod prompt;

pub use cloud_continuer::CloudContinuer;
