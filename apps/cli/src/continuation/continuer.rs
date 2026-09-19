use super::point::Point;

/// 一种续写办法：看一个预测点的上文，给出最多 [`super::SUGGESTIONS`] 条续写，最可能的在前。
/// 一条都不给表示这一次不弹（不算命中，也不算打扰）。
pub trait Continuer {
    /// 报告里的名字。
    fn name(&self) -> &str;

    /// 这个预测点的续写。
    fn suggest(&mut self, point: &Point) -> Vec<String>;
}
