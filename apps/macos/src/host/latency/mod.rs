//! 按键延迟打点：一键从系统发出事件到候选窗画完花了多久、花在哪一段，每分钟汇成一行日志。
//!
//! 只记耗时不记内容，info 级就写：排查「候选出得慢」时不用让用户开详细日志。

mod length_bucket;
mod recorder;
mod stage;

pub use recorder::LatencyRecorder;
pub use stage::Stage;
