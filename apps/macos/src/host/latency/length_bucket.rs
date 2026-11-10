//! 查询耗时按缓冲区长度分的桶：看慢的是首键、普通长度，还是长串。

/// 这一键查询时缓冲区有多长。边界跟着 Core 里行为会变的地方走：
/// 首键是单字母前缀查询（命中最多），25 个字母起才做长串局部纠错（`correction::local`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LengthBucket {
    /// 组句第一键。
    First,

    /// 2–8 个字母：一两个词。
    Short,

    /// 9–24 个字母：一句话，整句转换在跑，还不到长串局部纠错的门槛。
    Sentence,

    /// 25 个字母及以上：长串，原样切不动时会做局部纠错。
    Long,
}

impl LengthBucket {
    /// 全部桶，按日志里的顺序。
    pub(super) const ALL: [LengthBucket; 4] = [
        LengthBucket::First,
        LengthBucket::Short,
        LengthBucket::Sentence,
        LengthBucket::Long,
    ];

    /// 缓冲区有 `letters` 个字符时落在哪个桶。
    pub(super) fn of(letters: usize) -> Self {
        match letters {
            0 | 1 => LengthBucket::First,
            2..=8 => LengthBucket::Short,
            9..=24 => LengthBucket::Sentence,
            _ => LengthBucket::Long,
        }
    }

    /// 日志里的名字。
    pub(super) fn label(self) -> &'static str {
        match self {
            LengthBucket::First => "首键",
            LengthBucket::Short => "2–8",
            LengthBucket::Sentence => "9–24",
            LengthBucket::Long => "25+",
        }
    }

    pub(super) fn index(self) -> usize {
        self as usize
    }
}
