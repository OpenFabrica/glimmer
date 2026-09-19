use std::collections::HashMap;

use glimmer_core::{InputLogEntry, InputSource};

use super::is_han;
use super::piece::Piece;
use super::segment::Segment;
use crate::replay::Line;

/// 从输入日志拼出来的文本流：按段分好的文字块，加上几个全局计数。
#[derive(Debug, Default)]
pub struct TextStream {
    /// 非空的段，按日志顺序。
    pub segments: Vec<Segment>,

    /// 留在文本流里的上屏条数。
    pub commits: usize,

    /// 被 `retract` 去掉的上屏条数。
    pub retracted: usize,

    /// 解析不了的行数。
    pub unparsable: usize,

    /// 中文上屏（词 / 整句、非英文模式、全是汉字）的键数之和与字数之和，算平均每字键数。
    pub keys: usize,
    pub chars: usize,
}

impl TextStream {
    /// 读整份日志。`commit.text` 与 `passthrough.text` 按顺序拼；`break` 与 `session` 是段落边界；
    /// `retract` 指到的那条上屏从文本流里去掉（用户当场删了它，它不是最终文本）。
    pub fn parse(log: &str) -> Self {
        let mut stream = Self::default();
        let mut current = Segment::default();
        // 本会话里上屏 `id` → 它在 `current` 里的下标。`id` 每个进程从头数，换会话就清；
        // 撤销总是紧跟着被撤的那次上屏，所以只在当前段里找
        let mut by_id: HashMap<u64, usize> = HashMap::new();
        // 直通记录自己的时间戳是它落盘的时刻，与前一条上屏几乎同时：直接沿用前面最近的日期
        let mut day = String::new();
        for raw in log.lines() {
            if raw.trim().is_empty() {
                continue;
            }
            let Ok(line) = serde_json::from_str::<Line>(raw) else {
                stream.unparsable += 1;
                continue;
            };
            if let Some(date) = line.t.get(..10) {
                day = date.to_owned();
            }
            match line.entry {
                InputLogEntry::Session { .. } | InputLogEntry::Break { .. } => {
                    stream.close(&mut current);
                    by_id.clear();
                }
                InputLogEntry::Passthrough { text } => current.pieces.push(Piece {
                    text,
                    day: day.clone(),
                    commit: false,
                    app: None,
                }),
                InputLogEntry::Retract { of, .. } => {
                    if let Some(index) = by_id.remove(&of) {
                        // 清空文字而不是删掉这一块：后面的下标不用跟着挪，空块在 `close` 里一起丢
                        current.pieces[index].text.clear();
                        stream.retracted += 1;
                    }
                }
                InputLogEntry::Commit(commit) => {
                    // 旧日志里回车 / 失焦记的空上屏：当段落边界（与回放一致）
                    if commit.text.is_empty() {
                        if commit.keys.is_empty() {
                            stream.close(&mut current);
                            by_id.clear();
                        }
                        continue;
                    }
                    let chinese = !commit.english
                        && matches!(commit.source, InputSource::Word | InputSource::Sentence)
                        && commit.text.chars().all(is_han);
                    if chinese {
                        stream.keys += commit.keys.chars().count();
                        stream.chars += commit.text.chars().count();
                    }
                    by_id.insert(commit.id, current.pieces.len());
                    current.pieces.push(Piece {
                        text: commit.text,
                        day: day.clone(),
                        commit: true,
                        app: commit.app,
                    });
                }
                InputLogEntry::Retype { .. } | InputLogEntry::Prediction { .. } => {}
            }
        }
        stream.close(&mut current);
        stream
    }

    /// 收掉当前这一段：丢掉被撤销清空的块，段里还有东西就收进 `segments`。
    fn close(&mut self, current: &mut Segment) {
        let mut segment = std::mem::take(current);
        segment.pieces.retain(|piece| !piece.text.is_empty());
        if segment.pieces.is_empty() {
            return;
        }
        self.commits += segment.pieces.iter().filter(|p| p.commit).count();
        self.segments.push(segment);
    }

    /// 该用户平均每个汉字敲几个键；一条中文上屏都没有时按全拼的常见值 2.5 算。
    pub fn keys_per_char(&self) -> f64 {
        if self.chars == 0 {
            2.5
        } else {
            self.keys as f64 / self.chars as f64
        }
    }

    /// 日志里出现过的日期，升序去重。
    pub fn days(&self) -> Vec<String> {
        let mut days: Vec<String> = self
            .segments
            .iter()
            .flat_map(|s| s.pieces.iter().map(|p| p.day.clone()))
            .collect();
        days.sort_unstable();
        days.dedup();
        days
    }
}
