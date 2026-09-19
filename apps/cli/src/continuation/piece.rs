/// 文本流里的一块：一次上屏的文字，或一条直通记录（标点、回车、空格、英文模式的字母）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    /// 文字。
    pub text: String,

    /// 记下它的那一天（时间戳的 `YYYY-MM-DD`），按天留出用。
    pub day: String,

    /// 是不是上屏；只有上屏之后才设预测点，个人 n-gram 也只拿上屏当词。
    pub commit: bool,

    /// 上屏时所在的应用；直通记录没有。
    pub app: Option<String>,
}
