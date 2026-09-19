//! 续写评测的单测：文本流怎么拼、预测点怎么设、怎么算命中、按天怎么切。日志全是造的。

use super::board::Board;
use super::continuer::Continuer;
use super::ngram_continuer::NgramContinuer;
use super::outcome::Outcome;
use super::personal_table::PersonalTable;
use super::point::Point;
use super::tally::Tally;
use super::text_stream::TextStream;
use super::{sample_indices, split_days};

/// 造一条上屏日志行。
fn commit(day: &str, id: u64, keys: &str, text: &str) -> String {
    format!(
        r#"{{"t":"{day}T10:00:00+08:00","event":"commit","id":{id},"scope":"{keys}","keys":"{keys}","pinyin":"","corrected":false,"text":"{text}","source":"word","index":0,"top":[],"scheme":"","english":false,"app":"com.example.chat"}}"#
    )
}

/// 造一条别的事件。
fn event(day: &str, body: &str) -> String {
    format!(r#"{{"t":"{day}T10:00:01+08:00","event":{body}}}"#)
}

/// 一份两段的小日志：第一段里有撤销与标点，第二段很短。
fn sample_log() -> String {
    [
        event(
            "2026-09-01",
            r#""session","v":1,"version":"0","platform":"cli","model":false,"scheme":"""#,
        ),
        commit("2026-09-01", 1, "jintian", "今天"),
        commit("2026-09-01", 2, "xiawu", "下舞"),
        event(
            "2026-09-01",
            r#""retract","of":2,"text":"下舞","chosen":"下午""#,
        ),
        commit("2026-09-01", 3, "xiawu", "下午"),
        commit("2026-09-01", 4, "women", "我们"),
        commit("2026-09-01", 5, "kaihui", "开会"),
        event("2026-09-01", r#""passthrough","text":"，""#),
        commit("2026-09-01", 6, "taolun", "讨论"),
        commit("2026-09-01", 7, "paixu", "排序"),
        event("2026-09-01", r#""break","app":"com.example.notes""#),
        commit("2026-09-02", 8, "haode", "好的"),
        "这一行不是 JSON".to_owned(),
    ]
    .join("\n")
}

#[test]
fn stream_joins_commits_and_passthrough_and_drops_retracted() {
    let stream = TextStream::parse(&sample_log());
    assert_eq!(stream.segments.len(), 2);
    assert_eq!(stream.retracted, 1);
    assert_eq!(stream.unparsable, 1);
    assert_eq!(stream.commits, 7);
    let text: String = stream.segments[0]
        .pieces
        .iter()
        .map(|p| p.text.as_str())
        .collect();
    assert_eq!(text, "今天下午我们开会，讨论排序");
    assert_eq!(stream.days(), ["2026-09-01", "2026-09-02"]);
    // 撤销掉的那条不是最终文本，但键是真敲过的：平均每字键数照算它
    let keys = "jintian xiawu xiawu women kaihui taolun paixu haode".replace(' ', "");
    assert!((stream.keys_per_char() - keys.len() as f64 / 16.0).abs() < 1e-9);
}

#[test]
fn points_need_eight_han_characters_of_context_in_the_same_segment() {
    let stream = TextStream::parse(&sample_log());
    let points = stream.segments[0].points();
    // 「今天下午我们开会」满 8 个汉字才有第一个点；标点不算汉字
    let contexts: Vec<&str> = points.iter().map(|p| p.context.as_str()).collect();
    assert_eq!(
        contexts,
        [
            "今天下午我们开会",
            "今天下午我们开会，讨论",
            "今天下午我们开会，讨论排序"
        ]
    );
    assert_eq!(points[0].answer, "，讨论排序");
    assert_eq!(points[0].previous, "开会");
    assert_eq!(points[0].earlier.as_deref(), Some("我们"));
    // 标点之后上文链断了：没有再前一个词
    assert_eq!(points[1].earlier, None);
    assert_eq!(points[1].han, 10);
    // 段尾没有下文；下一段的字不算
    assert_eq!(points[2].answer, "");
    assert_eq!(points[2].app.as_deref(), Some("com.example.chat"));
    // 第二段只有两个字，不设点
    assert!(stream.segments[1].points().is_empty());
}

#[test]
fn context_and_answer_are_capped() {
    let mut lines = Vec::new();
    for id in 0..40 {
        lines.push(commit("2026-09-01", id, "ceshi", "测试"));
    }
    let stream = TextStream::parse(&lines.join("\n"));
    let points = stream.segments[0].points();
    // 倒数第 8 个点：前面 66 个字、后面 14 个字，两头都超了上限
    let late = &points[points.len() - 8];
    assert_eq!(late.context.chars().count(), 64);
    assert_eq!(late.answer.chars().count(), 12);
}

#[test]
fn a_hit_needs_two_matching_leading_characters() {
    let answer = "我们开会吧";
    let judge = |texts: &[&str]| {
        let owned: Vec<String> = texts.iter().map(|t| (*t).to_owned()).collect();
        Outcome::judge(&owned, answer)
    };
    // 第一条只对一个字不算；第二条对了三个字
    let outcome = judge(&["我的", "我们开始", "你好"]);
    assert_eq!(
        (outcome.shown, outcome.first, outcome.prefix),
        (true, false, 3)
    );
    assert!(outcome.hit());
    // 第一条就中；几条都中取最长的
    let outcome = judge(&["我们", "我们开会吧好的"]);
    assert_eq!((outcome.first, outcome.prefix), (true, 5));
    // 第四条不看
    assert!(!judge(&["一", "二", "三", "我们开会"]).hit());
    // 没给续写：没弹，不算打扰
    let silent = judge(&[]);
    assert_eq!(silent, Outcome::default());
    let mut tally = Tally::default();
    for outcome in [judge(&["我们"]), judge(&["你好"]), silent] {
        tally.add(outcome);
    }
    assert_eq!((tally.points, tally.shown, tally.top3), (3, 2, 1));
    assert_eq!(tally.disturbed(), 1);
    assert!((tally.disturb_rate() - 1.0 / 3.0).abs() < 1e-9);
}

#[test]
fn days_split_four_to_one_and_keep_a_day_on_each_side() {
    let days: Vec<String> = (1..=5).map(|d| format!("2026-09-0{d}")).collect();
    let (train, eval) = split_days(&days).unwrap();
    assert_eq!((train.len(), eval), (4, &days[4..]));
    let (train, eval) = split_days(&days[..2]).unwrap();
    assert_eq!((train.len(), eval.len()), (1, 1));
    let ten: Vec<String> = (10..20).map(|d| format!("2026-09-{d}")).collect();
    assert_eq!(split_days(&ten).unwrap().1.len(), 2);
    assert!(split_days(&days[..1]).is_none());
}

#[test]
fn sampling_is_even_and_repeatable() {
    assert_eq!(sample_indices(10, 5), [0, 2, 4, 6, 8]);
    assert_eq!(sample_indices(3, 300), [0, 1, 2]);
    assert!(sample_indices(0, 300).is_empty());
    assert_eq!(sample_indices(1000, 300), sample_indices(1000, 300));
}

#[test]
fn personal_table_learns_only_the_training_days() {
    let log = [
        commit("2026-09-01", 1, "women", "我们"),
        commit("2026-09-01", 2, "kaihui", "开会"),
        commit("2026-09-01", 3, "ba", "吧"),
        event("2026-09-01", r#""passthrough","text":"。""#),
        commit("2026-09-01", 4, "women", "我们"),
        commit("2026-09-01", 5, "kaihui", "开会"),
        commit("2026-09-02", 6, "women", "我们"),
        commit("2026-09-02", 7, "chifan", "吃饭"),
    ]
    .join("\n");
    let stream = TextStream::parse(&log);
    let mut table = PersonalTable::default();
    for segment in &stream.segments {
        table.learn(segment, &["2026-09-01".to_owned()]);
    }
    // 第二天的「我们 吃饭」没学；句号断链，「吧 我们」也没有
    assert_eq!(table.pair_count(), 2);
    let (after, seen) = table.successors(None, "我们");
    assert_eq!((after.len(), seen), (1, 2));
    assert_eq!(after[0].0, "开会");
    assert_eq!(table.successors(None, "吧"), (Vec::new(), 0));

    // 没有静态模型时基线只靠个人表：接出「开会吧」
    let mut continuer = NgramContinuer::new(table, None);
    let point = Point {
        day: "2026-09-02".to_owned(),
        app: None,
        context: "今天下午三点钟左右我们".to_owned(),
        han: 11,
        previous: "我们".to_owned(),
        earlier: None,
        answer: "吃饭".to_owned(),
    };
    assert_eq!(continuer.suggest(&point), ["开会吧"]);
}

#[test]
fn board_buckets_by_context_length_and_application() {
    let point = |han: usize, app: Option<&str>| Point {
        day: String::new(),
        app: app.map(str::to_owned),
        context: String::new(),
        han,
        previous: String::new(),
        earlier: None,
        answer: String::new(),
    };
    let points = [
        point(8, Some("a")),
        point(15, Some("a")),
        point(16, Some("b")),
        point(64, None),
    ];
    let hit = Outcome {
        shown: true,
        first: true,
        prefix: 2,
    };
    let outcomes = [hit, Outcome::default(), hit, hit];
    let board = Board::build("测试", &points, &outcomes);
    assert_eq!((board.overall.points, board.overall.top3), (4, 3));
    let lengths: Vec<usize> = board.by_length.iter().map(|(_, t)| t.points).collect();
    assert_eq!(lengths, [2, 1, 1]);
    assert_eq!(board.by_app[0].0, "a");
    assert_eq!(board.by_app[0].1.top3, 1);
    assert!(board.by_app.iter().any(|(name, _)| name == "（未知应用）"));
}
