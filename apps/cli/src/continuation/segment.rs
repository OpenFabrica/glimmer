use super::piece::Piece;
use super::point::Point;
use super::{ANSWER_CHARS, CONTEXT_CHARS, MIN_CONTEXT_HAN, is_han};

/// 一段：两个边界（`break` / `session`）之间按顺序排的文字块。日志不记应用里的光标前文，
/// 「上文」只能是同一段里前面已上屏的文字——这是近似：用户挪过光标、贴过字、删过字，这里都看不到。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Segment {
    /// 按上屏顺序排的文字块。
    pub pieces: Vec<Piece>,
}

impl Segment {
    /// 这一段里的全部预测点：每次上屏之后设一个，上文不够 [`MIN_CONTEXT_HAN`] 个汉字的不设。
    pub fn points(&self) -> Vec<Point> {
        let mut points = Vec::new();
        for (index, piece) in self.pieces.iter().enumerate() {
            if !piece.commit {
                continue;
            }
            let before: String = self.pieces[..=index]
                .iter()
                .map(|p| p.text.as_str())
                .collect();
            let skip = before.chars().count().saturating_sub(CONTEXT_CHARS);
            let context: String = before.chars().skip(skip).collect();
            let han = context.chars().filter(|&c| is_han(c)).count();
            if han < MIN_CONTEXT_HAN {
                continue;
            }
            let answer: String = self.pieces[index + 1..]
                .iter()
                .flat_map(|p| p.text.chars())
                .take(ANSWER_CHARS)
                .collect();
            let earlier = index
                .checked_sub(1)
                .map(|i| &self.pieces[i])
                .filter(|p| p.commit)
                .map(|p| p.text.clone());
            points.push(Point {
                day: piece.day.clone(),
                app: piece.app.clone(),
                context,
                han,
                previous: piece.text.clone(),
                earlier,
                answer,
            });
        }
        points
    }
}
