//! 概率插值、未知词、批量一致性和端点回归。

use glimmer_core::english::NgramHistory;
use glimmer_core::sentence::{Context, LanguageModel};

use super::MixtureModel;
use crate::NgramModel;

fn primary() -> NgramModel {
    NgramModel::parse(
        "<s>\t100\n我\t100\n知道\t80\n直到\t20\n",
        "我\t知道\t70\n我\t直到\t10\n",
        "",
    )
    .unwrap()
}

fn secondary() -> NgramModel {
    NgramModel::parse(
        "<s>\t100\n我\t100\n知道\t20\n直到\t80\n新词\t10\n",
        "我\t知道\t10\n我\t直到\t70\n",
        "",
    )
    .unwrap()
}

#[test]
fn probability_is_arithmetic_mixture() {
    let context = Context::after("我");
    let a = primary().log_prob(context, "知道").unwrap().exp();
    let b = secondary().log_prob(context, "知道").unwrap().exp();
    let model = MixtureModel::new(primary(), secondary(), 0.3).unwrap();
    let actual = model.log_prob(context, "知道").unwrap().exp();
    assert!((actual - (0.7 * a + 0.3 * b)).abs() < 1e-12);
}

#[test]
fn endpoints_preserve_unknown_words_and_successors() {
    for weight in [0.0, 1.0] {
        let original = if weight == 0.0 {
            primary()
        } else {
            secondary()
        };
        let mixed = MixtureModel::new(primary(), secondary(), weight).unwrap();
        let words = ["我", "知道", "直到", "新词", "未知"];
        assert_eq!(
            mixed.log_probs(NgramHistory::START, &words),
            original.log_probs(NgramHistory::START, &words)
        );
        assert_eq!(
            mixed.successors(NgramHistory::Previous("我"), &mut |_| true),
            original.successors(NgramHistory::Previous("我"), &mut |_| true)
        );
    }
}

#[test]
fn batch_matches_single_scoring_in_all_histories() {
    let mixed = MixtureModel::new(primary(), secondary(), 0.2).unwrap();
    for context in [
        Context::START,
        Context::after("我"),
        Context::after("陌生上文"),
    ] {
        let words = ["知道", "直到", "新词", "未知"];
        let actual = mixed.log_probs(NgramHistory::Context(context), &words);
        for (word, value) in words.into_iter().zip(actual) {
            assert_eq!(value, mixed.log_prob(context, word));
        }
    }
}

#[test]
fn one_sided_word_keeps_its_mixture_mass() {
    let probability = secondary().log_prob(Context::START, "新词").unwrap();
    let mixed = MixtureModel::new(primary(), secondary(), 0.25).unwrap();
    assert!(
        (mixed.log_prob(Context::START, "新词").unwrap() - probability - 0.25_f64.ln()).abs()
            < 1e-12
    );
    assert_eq!(mixed.log_prob(Context::START, "未知"), None);
}

#[test]
fn interior_weight_keeps_primary_recall() {
    let expected = primary().successors(NgramHistory::Previous("我"), &mut |_| true);
    let mixed = MixtureModel::new(primary(), secondary(), 0.3).unwrap();
    assert_eq!(
        mixed.successors(NgramHistory::Previous("我"), &mut |_| true),
        expected
    );
}

#[test]
fn invalid_weights_fail_explicitly() {
    for weight in [f64::NAN, f64::INFINITY, -0.1, 1.1] {
        assert!(MixtureModel::new(primary(), secondary(), weight).is_err());
    }
}
