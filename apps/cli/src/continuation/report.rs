use std::fmt;

use super::board::Board;
use super::tally::{Tally, ratio};
use super::{
    ANSWER_CHARS, CONTEXT_CHARS, HIT_CHARS, MAX_DISTURB_RATE, MIN_CONTEXT_HAN, MIN_TOP3_RATE,
};

/// 续写评测的报告：只有汇总数字，不带任何日志原文。
#[derive(Debug, Default)]
pub struct Report {
    /// 学习用的天、评测用的天。
    pub train_days: Vec<String>,
    pub eval_days: Vec<String>,

    /// 段数、留在文本流里的上屏数、被撤销去掉的上屏数、解析不了的行数。
    pub segments: usize,
    pub commits: usize,
    pub retracted: usize,
    pub unparsable: usize,

    /// 学习天里的预测点数（只是参考，不评）。
    pub train_points: usize,

    /// 评测天里段尾的预测点数：后面没有下文，判不了，不进下面的表。
    pub tail_points: usize,

    /// 平均每字键数。
    pub keys_per_char: f64,

    /// 个人表学到的 (前词, 后词) 对数。
    pub personal_pairs: usize,

    /// 各办法在全部评测点上的成绩。
    pub boards: Vec<Board>,

    /// 云端那一档：抽样点上的成绩；没跑为 `None`。
    pub cloud: Option<Board>,

    /// 云端发出的请求数与失败数。
    pub cloud_requests: usize,
    pub cloud_failures: usize,

    /// 本地各办法在云端同一批抽样点上的成绩（名字, 计数），与云端并排比。
    pub on_sample: Vec<(String, Tally)>,
}

/// 百分比，一位小数。
fn percent(value: f64) -> String {
    format!("{:.1}%", value * 100.0)
}

impl Report {
    /// 一行计数：点数、两个命中率、弹出率、打扰率、省键。
    fn write_tally(&self, f: &mut fmt::Formatter<'_>, label: &str, tally: &Tally) -> fmt::Result {
        let saved = tally.prefix_chars as f64 * self.keys_per_char;
        writeln!(
            f,
            "  {label:<24} {:>5} 点  第一条 {:>6}  前三条 {:>6}  弹出 {:>6}  打扰 {:>6}  省键/点 {:>5.2}  省键/命中 {:>5.2}",
            tally.points,
            percent(ratio(tally.first, tally.points)),
            percent(tally.top3_rate()),
            percent(ratio(tally.shown, tally.points)),
            percent(tally.disturb_rate()),
            saved / tally.points.max(1) as f64,
            saved / tally.top3.max(1) as f64,
        )
    }

    /// 一种办法的整张表，末尾是过没过门槛。`tails` 是与这张表同一批点对应的段尾点数；抽样的表没有这个数，给 `None`。
    fn write_board(
        &self,
        f: &mut fmt::Formatter<'_>,
        board: &Board,
        tails: Option<usize>,
    ) -> fmt::Result {
        writeln!(f, "\n[{}]", board.name)?;
        self.write_tally(f, "全部", &board.overall)?;
        for (label, tally) in board.by_length.iter().chain(&board.by_app) {
            if tally.points > 0 {
                self.write_tally(f, label, tally)?;
            }
        }
        let overall = &board.overall;
        // 段尾的点判不了；最坏的情形是它们全弹了、全是打扰
        if let Some(tails) = tails {
            writeln!(
                f,
                "  段尾 {tails} 个点也算打扰（假设都弹）时：打扰 {}",
                percent(ratio(overall.disturbed() + tails, overall.points + tails)),
            )?;
        }
        let passed =
            overall.top3_rate() >= MIN_TOP3_RATE && overall.disturb_rate() <= MAX_DISTURB_RATE;
        writeln!(
            f,
            "  门槛（前三条 ≥ {} 且 打扰 ≤ {}）：{}",
            percent(MIN_TOP3_RATE),
            percent(MAX_DISTURB_RATE),
            if passed { "过" } else { "不过" },
        )
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "续写评测：日志 {} 天，学习 {} 天（{}），评 {} 天（{}）",
            self.train_days.len() + self.eval_days.len(),
            self.train_days.len(),
            self.train_days.join(" "),
            self.eval_days.len(),
            self.eval_days.join(" "),
        )?;
        writeln!(
            f,
            "文本流：{} 段，上屏 {} 条（撤销去掉 {} 条，解析不了 {} 行）；个人表 {} 对；平均每字 {:.2} 键",
            self.segments,
            self.commits,
            self.retracted,
            self.unparsable,
            self.personal_pairs,
            self.keys_per_char,
        )?;
        writeln!(
            f,
            "预测点：学习天 {} 个（不评），评测天 {} 个，另有段尾 {} 个没有下文不评",
            self.train_points,
            self.boards.first().map_or(0, |b| b.overall.points),
            self.tail_points,
        )?;
        writeln!(
            f,
            "口径：上文 = 同段已上屏的文字（日志不记光标前文，是近似），至少 {MIN_CONTEXT_HAN} 个汉字、最多 {CONTEXT_CHARS} 字；答案取后面 {ANSWER_CHARS} 字；命中 = 开头 {HIT_CHARS} 字以上相同；各比例的分母都是预测点数；省键 = 公共前缀字数 × 平均每字键数，没扣选择键"
        )?;
        for board in &self.boards {
            self.write_board(f, board, Some(self.tail_points))?;
        }
        if let Some(cloud) = &self.cloud {
            self.write_board(f, cloud, None)?;
            writeln!(
                f,
                "  云端请求 {} 次，失败 {} 次（失败的点当没弹）",
                self.cloud_requests, self.cloud_failures
            )?;
            writeln!(f, "\n[同一批抽样点上的本地办法]")?;
            for (name, tally) in &self.on_sample {
                self.write_tally(f, name, tally)?;
            }
        }
        Ok(())
    }
}
