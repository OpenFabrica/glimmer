//! 文字准确率：长串单处错误召回与有上文的词级重排。

use super::*;
use crate::sentence::SentenceScorer;

struct PrefersWord;

impl SentenceScorer for PrefersWord {
    fn score(&self, _: &str, texts: &[&str]) -> Vec<f64> {
        texts
            .iter()
            .map(|text| if *text == "词频" { -1.0 } else { -50.0 })
            .collect()
    }
}

#[test]
fn context_rescoring_promotes_an_existing_full_word() {
    let mut engine =
        Engine::new(Dictionary::parse("次品\tci pin\t10000\n词频\tci pin\t100\n").unwrap())
            .with_sentence_scorer(Box::new(PrefersWord), None, None, None);
    engine.set_surrounding_before(Some("统计".to_owned()));
    engine.set_input("cipin");
    assert_eq!(engine.query().unwrap().candidates.items[0].text, "词频");
}

#[test]
fn long_typo_recovers_the_complete_sentence() {
    let dictionary = Dictionary::parse(
        "我们\two men\t1000\n需要\txu yao\t1000\n提高\tti gao\t1000\n输入\tshu ru\t1000\n准确率\tzhun que lv\t1000\n",
    )
    .unwrap();
    let mut engine = Engine::new(dictionary);
    engine.set_input("womenxuyaotigaoshuruzhunquvlv");
    let query = engine.query().unwrap();
    assert_eq!(query.candidates.items[0].text, "我们需要提高输入准确率");
    assert_eq!(
        query.correction.unwrap().corrected,
        "womenxuyaotigaoshuruzhunquelv"
    );
}

#[test]
fn a_valid_long_partial_tail_does_not_trigger_local_edits() {
    let mut engine = Engine::new(Dictionary::parse("我们\two men\t1000\n需要\txu yao\t1000\n提高\tti gao\t1000\n输入\tshu ru\t1000\n准确率\tzhun que lv\t1000\n").unwrap());
    engine.set_input("womenxuyaotigaoshuruzhunquel");
    assert!(engine.query().unwrap().correction.is_none());
}

#[test]
fn word_rescoring_keeps_no_context_and_explicit_choices() {
    let mut engine =
        Engine::new(Dictionary::parse("次品\tci pin\t10000\n词频\tci pin\t100\n").unwrap())
            .with_learner(Box::new(CountingLearner(HashMap::new())))
            .with_sentence_scorer(Box::new(PrefersWord), None, None, None);
    engine.set_input("cipin");
    assert_eq!(engine.query().unwrap().candidates.items[0].text, "次品");
    let choice = engine.query().unwrap().candidates.items[0].clone();
    engine.commit(&choice);
    engine.break_chain();
    engine.set_surrounding_before(Some("统计".to_owned()));
    engine.set_input("cipin");
    assert_eq!(engine.query().unwrap().candidates.items[0].text, "次品");
}

#[test]
fn asynchronous_word_rescoring_waits_for_complete_scores() {
    let mut engine =
        Engine::new(Dictionary::parse("次品\tci pin\t10000\n词频\tci pin\t100\n").unwrap())
            .with_async_sentence_scorer(Box::new(PrefersWord), None, None, None);
    engine.set_surrounding_before(Some("统计".to_owned()));
    engine.set_input("cipin");
    assert_eq!(engine.query().unwrap().candidates.items[0].text, "次品");
    assert!(engine.request_rescoring());
    let started = std::time::Instant::now();
    while !engine.poll_rescoring() {
        assert!(started.elapsed() < std::time::Duration::from_secs(5));
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert_eq!(engine.query().unwrap().candidates.items[0].text, "词频");
}

/// 句中选过的词，换到句首（上屏链断了，但应用里还有前文给模型看）也不能被模型的胜出词顶掉：
/// 选择次数按位置分桶记，可「用户在这串字母下亲手选过它」这件事与位置无关。
#[test]
fn word_rescoring_respects_a_choice_made_in_the_other_position() {
    let dictionary =
        Dictionary::parse("次品\tci pin\t10000\n词频\tci pin\t100\n统计\ttong ji\t1000\n").unwrap();
    let mut engine = Engine::new(dictionary)
        .with_learner(Box::new(CountingLearner(HashMap::new())))
        .with_sentence_scorer(Box::new(PrefersWord), None, None, None);
    engine.set_input("tongji");
    let previous = engine.query().unwrap().candidates.items[0].clone();
    engine.commit(&previous);
    assert_eq!(engine.choice_position(), ChoicePosition::Continuation);
    engine.set_input("cipin");
    let items = engine.query().unwrap().candidates.items;
    let choice = items.iter().find(|c| c.text == "次品").unwrap().clone();
    engine.commit(&choice);
    engine.break_chain();
    engine.set_surrounding_before(Some("统计".to_owned()));
    assert_eq!(engine.choice_position(), ChoicePosition::SentenceStart);
    engine.set_input("cipin");
    assert_eq!(engine.query().unwrap().candidates.items[0].text, "次品");
}

/// 按上文偏爱 她 的打分器：上文里有 她 时给 她 高分。
struct PrefersHer;

impl SentenceScorer for PrefersHer {
    fn score(&self, context: &str, texts: &[&str]) -> Vec<f64> {
        texts
            .iter()
            .map(|text| {
                if *text == "她" && context.contains('她') {
                    -1.0
                } else {
                    -5.0
                }
            })
            .collect()
    }
}

fn pronoun_dictionary() -> Dictionary {
    Dictionary::parse("他\tta\t10000\n她\tta\t5000\n它\tta\t3000\n").unwrap()
}

#[test]
fn single_syllable_follows_the_context_when_the_model_is_confident() {
    let mut engine = Engine::new(pronoun_dictionary()).with_sentence_scorer(
        Box::new(PrefersHer),
        None,
        None,
        None,
    );
    engine.set_input("ta");
    assert_eq!(engine.query().unwrap().candidates.items[0].text, "他");
    engine.set_surrounding_before(Some("我昨天见到她了".to_owned()));
    engine.set_input("ta");
    assert_eq!(engine.query().unwrap().candidates.items[0].text, "她");
    // 上文里没有 她：模型给的分一样，不够门槛，顺序不动
    engine.set_surrounding_before(Some("我昨天见到老王了".to_owned()));
    engine.set_input("ta");
    assert_eq!(engine.query().unwrap().candidates.items[0].text, "他");
}

#[test]
fn single_syllable_rescoring_keeps_an_explicit_choice() {
    let mut engine = Engine::new(pronoun_dictionary())
        .with_learner(Box::new(CountingLearner(HashMap::new())))
        .with_sentence_scorer(Box::new(PrefersHer), None, None, None);
    engine.set_input("ta");
    let choice = engine.query().unwrap().candidates.items[0].clone();
    assert_eq!(choice.text, "他");
    engine.commit(&choice);
    engine.break_chain();
    engine.set_surrounding_before(Some("我昨天见到她了".to_owned()));
    engine.set_input("ta");
    assert_eq!(engine.query().unwrap().candidates.items[0].text, "他");
}

#[test]
fn asynchronous_single_syllable_rescoring_waits_for_scores() {
    let mut engine = Engine::new(pronoun_dictionary()).with_async_sentence_scorer(
        Box::new(PrefersHer),
        None,
        None,
        None,
    );
    engine.set_surrounding_before(Some("我昨天见到她了".to_owned()));
    engine.set_input("ta");
    assert_eq!(engine.query().unwrap().candidates.items[0].text, "他");
    assert!(engine.request_rescoring());
    let started = std::time::Instant::now();
    while !engine.poll_rescoring() {
        assert!(started.elapsed() < std::time::Duration::from_secs(5));
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert_eq!(engine.query().unwrap().candidates.items[0].text, "她");
}
