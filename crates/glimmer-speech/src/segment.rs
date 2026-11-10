//! 转写片段的结束时间与文字；起点由 Transcript 的有序索引保存。

pub(crate) struct Segment {
    pub end: u64,

    pub text: String,
}
