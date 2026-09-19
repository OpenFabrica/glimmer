/// 一个预测点：某次上屏刚结束、下一个键还没敲的那一刻。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Point {
    /// 那次上屏是哪一天。
    pub day: String,

    /// 那次上屏所在的应用。
    pub app: Option<String>,

    /// 上文：同一段里到这次上屏为止的文字，最多 [`super::CONTEXT_CHARS`] 个字。
    pub context: String,

    /// 上文里的汉字数，分桶用。
    pub han: usize,

    /// 刚上屏的那个词（个人 n-gram 的前词）。
    pub previous: String,

    /// 再前一个上屏的词；中间隔着直通字符或在段首就是 `None`（输入法里上文链也在那里断）。
    pub earlier: Option<String>,

    /// 正确答案：同一段里接下来的文字，最多 [`super::ANSWER_CHARS`] 个字；段尾为空。
    pub answer: String,
}
