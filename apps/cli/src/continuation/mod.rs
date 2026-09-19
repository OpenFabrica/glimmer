//! 续写评测：回答「上屏之后不敲拼音、按上文猜接下来要打的字，一次给 3 条让用户选」值不值得做。
//!
//! 只是尺子，不碰引擎与壳。从输入日志拼出文本流（[`TextStream`]），每次上屏之后设一个预测点（[`Point`]），
//! 让几种办法（[`Continuer`]）各给 3 条续写，与用户真正接着打的字比。按天留出：前 80% 的天给个人 n-gram 学，后 20% 的天评。
//! 指标、门槛与已知偏差见 `docs/plan/model-eval.md` 的「上屏后续写」，做法与数字见 `docs/notes/continuation-eval.md`。
//! 报告只有汇总数字，不打印日志原文。

mod board;
mod cloud_run;
mod continuer;
mod neural_continuer;
mod ngram_continuer;
mod outcome;
mod personal_table;
mod piece;
mod point;
mod report;
mod segment;
mod setup;
mod tally;
mod text_stream;

#[cfg(test)]
mod tests;

use std::path::Path;
use std::time::Instant;

pub use report::Report;
pub use setup::Setup;

use board::Board;
use cloud_run::CloudRun;
use continuer::Continuer;
use neural_continuer::NeuralContinuer;
use ngram_continuer::NgramContinuer;
use outcome::Outcome;
use personal_table::PersonalTable;
use point::Point;
use tally::Tally;
use text_stream::TextStream;

/// 上文最多给多少个字，与 `PredictionPolicy.before` 的缺省值一致。
const CONTEXT_CHARS: usize = 64;

/// 上文至少要有多少个汉字才设预测点。
const MIN_CONTEXT_HAN: usize = 8;

/// 正确答案取接下来的多少个字；续写也最多写这么长。
const ANSWER_CHARS: usize = 12;

/// 一次给几条续写。
const SUGGESTIONS: usize = 3;

/// 续写的开头至少有几个字与答案相同才算命中。
const HIT_CHARS: usize = 2;

/// 学习天占全部天数的比例（分子 / 分母）。
const TRAIN_DAYS: (usize, usize) = (4, 5);

/// 立项门槛：前三条命中率不低于它。
const MIN_TOP3_RATE: f64 = 0.20;

/// 立项门槛：打扰率不高于它。
const MAX_DISTURB_RATE: f64 = 0.70;

/// 是不是汉字（CJK 统一表意文字基本区与扩展 A）。
fn is_han(c: char) -> bool {
    matches!(c, '\u{4E00}'..='\u{9FFF}' | '\u{3400}'..='\u{4DBF}')
}

/// 把天按先后切成学习天与评测天：前 80% 学习，两边都至少留一天。不足两天切不了，返回 `None`。
fn split_days(days: &[String]) -> Option<(&[String], &[String])> {
    if days.len() < 2 {
        return None;
    }
    let train = (days.len() * TRAIN_DAYS.0 / TRAIN_DAYS.1).clamp(1, days.len() - 1);
    Some(days.split_at(train))
}

/// 从 `total` 个点里等间隔抽 `sample` 个的下标（不放回、结果固定，重跑抽到的是同一批）；不够抽就全要。
fn sample_indices(total: usize, sample: usize) -> Vec<usize> {
    if sample >= total {
        return (0..total).collect();
    }
    (0..sample).map(|i| i * total / sample).collect()
}

/// 让一种办法把这些点都猜一遍。
fn outcomes(continuer: &mut dyn Continuer, points: &[Point]) -> Vec<Outcome> {
    let started = Instant::now();
    let found = points
        .iter()
        .map(|point| Outcome::judge(&continuer.suggest(point), &point.answer))
        .collect();
    tracing::info!(
        name = continuer.name(),
        points = points.len(),
        ms = started.elapsed().as_millis(),
        "一种办法跑完"
    );
    found
}

/// 跑一遍评测，返回报告。
pub fn run(path: &Path, setup: Setup) -> Result<Report, ContinueError> {
    let log = std::fs::read_to_string(path).map_err(|source| ContinueError::Read {
        path: path.to_owned(),
        source,
    })?;
    let stream = TextStream::parse(&log);
    let days = stream.days();
    let (train_days, eval_days) =
        split_days(&days).ok_or(ContinueError::NotEnoughDays(days.len()))?;

    let mut personal = PersonalTable::default();
    for segment in &stream.segments {
        personal.learn(segment, train_days);
    }
    let all: Vec<Point> = stream.segments.iter().flat_map(|s| s.points()).collect();
    let train_points = all.iter().filter(|p| train_days.contains(&p.day)).count();
    let (points, tails): (Vec<Point>, Vec<Point>) = all
        .into_iter()
        .filter(|p| eval_days.contains(&p.day))
        .partition(|p| !p.answer.is_empty());

    let mut report = Report {
        train_days: train_days.to_vec(),
        eval_days: eval_days.to_vec(),
        segments: stream.segments.len(),
        commits: stream.commits,
        retracted: stream.retracted,
        unparsable: stream.unparsable,
        train_points,
        tail_points: tails.len(),
        keys_per_char: stream.keys_per_char(),
        personal_pairs: personal.pair_count(),
        ..Report::default()
    };

    let mut local: Vec<Box<dyn Continuer>> =
        vec![Box::new(NgramContinuer::new(personal, setup.model))];
    if let Some(scorer) = setup.scorer {
        local.push(Box::new(NeuralContinuer::new(scorer)));
    }
    // 云端只抽一部分点；本地办法在同一批点上的成绩另记一份，才能并排比
    let sample = sample_indices(points.len(), setup.sample);
    for continuer in &mut local {
        let found = outcomes(continuer.as_mut(), &points);
        report
            .boards
            .push(Board::build(continuer.name(), &points, &found));
        let mut tally = Tally::default();
        for &index in &sample {
            tally.add(found[index]);
        }
        report.on_sample.push((continuer.name().to_owned(), tally));
    }
    if let Some(client) = setup.cloud {
        let sampled: Vec<Point> = sample.iter().map(|&i| points[i].clone()).collect();
        let mut cloud = CloudRun::new(client);
        let found = outcomes(&mut cloud, &sampled);
        let name = format!("{}（抽 {} 个点）", cloud.name(), sampled.len());
        report.cloud = Some(Board::build(&name, &sampled, &found));
        report.cloud_requests = cloud.requests;
        report.cloud_failures = cloud.failures;
    }
    Ok(report)
}

/// 续写评测的错误。
#[derive(Debug, thiserror::Error)]
pub enum ContinueError {
    #[error("cannot read input log {path}: {source}")]
    Read {
        path: std::path::PathBuf,
        #[source]
        source: std::io::Error,
    },

    /// 按天留出至少要两天。
    #[error("input log covers {0} day(s); the day-based hold-out needs at least 2")]
    NotEnoughDays(usize),
}
