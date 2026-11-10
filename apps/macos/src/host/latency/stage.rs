//! 一键里分开计时的各段。

/// 按键延迟的分段。前五段加起来约等于 [`Stage::FirstFrame`]；[`Stage::Rescored`] 是另一条线（模型的意见晚到）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// 系统发出按键事件到我们开始处理（IMK 排队与进程间送达）。
    Delivery,

    /// 向应用读东西：应用标识、光标前文、光标矩形。
    Read,

    /// Engine 查询与标注。
    Query,

    /// 向应用写 marked text。
    Write,

    /// 画位图、摆窗口、排到最前。
    Show,

    /// 按键事件发出到第一帧候选画完。
    FirstFrame,

    /// 按键事件发出到本地整句模型的分全部到齐、候选定稿（两轮重排都算完）。
    Rescored,
}

impl Stage {
    /// 全部分段，按日志里的顺序。
    pub const ALL: [Stage; 7] = [
        Stage::Delivery,
        Stage::Read,
        Stage::Query,
        Stage::Write,
        Stage::Show,
        Stage::FirstFrame,
        Stage::Rescored,
    ];

    /// 日志里的名字。
    pub fn label(self) -> &'static str {
        match self {
            Stage::Delivery => "送达",
            Stage::Read => "读应用",
            Stage::Query => "查询",
            Stage::Write => "写应用",
            Stage::Show => "显示",
            Stage::FirstFrame => "首帧",
            Stage::Rescored => "重排定稿",
        }
    }

    pub(super) fn index(self) -> usize {
        self as usize
    }
}
