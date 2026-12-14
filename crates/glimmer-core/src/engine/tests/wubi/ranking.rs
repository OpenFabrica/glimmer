//! 三四码的字频、个人调频和表情位置。

use super::*;

fn ranked_engine(table: &str, fixed: usize) -> Engine {
    let base = Dictionary::parse(
        "去\tqu\t10000\n云\tyun\t800\n支\tzhi\t550\n行\txing\t500\n行\thang\t400\n",
    )
    .unwrap();
    let mut engine = Engine::new(base).with_learner(Box::new(CountingLearner(HashMap::new())));
    engine.set_wubi(Some(WubiScheme::new(
        Variant::Wubi98,
        Dictionary::parse(table).unwrap(),
        Options {
            fixed_order_length: fixed,
            ..Options::default()
        },
    )));
    engine.set_phonetic(false);
    engine
}

#[test]
fn accidental_selection_is_stable_but_repeated_commits_can_win() {
    for table in [
        "去\tfcu\t695000000\n支\tfcu\t230000000\n云\tfcu\t169000000\n",
        "去\tfcu\t1105354\n云\tfcu\t1105353\n支\tfcu\t1105352\n",
        "去\tfcu\t1000000\n支\tfcu\t500000\n云\tfcu\t333333\n",
    ] {
        let mut engine = ranked_engine(table, 2);
        assert_eq!(wubi_texts(&mut engine, "fcu")[0], "去");
        for i in 1..=5 {
            let cloud = engine
                .query()
                .unwrap()
                .candidates
                .items
                .into_iter()
                .find(|c| c.text == "云")
                .unwrap();
            assert_eq!(engine.commit(&cloud), "云");
            engine.break_chain();
            let first = &wubi_texts(&mut engine, "fcu")[0];
            if i == 1 {
                assert_eq!(first, "去");
            }
            if i == 5 {
                assert_eq!(first, "云");
            }
        }
    }
}

#[test]
fn near_ties_use_all_readings_and_respect_fixed_codes_and_words() {
    let table =
        "云\tfcu\t100001\n行\tfcu\t100000\n去\tfcua\t1000000\n云\tfcuu\t100001\n去\tfcuu\t100000\n";
    let mut engine = ranked_engine(table, 2);
    assert_eq!(wubi_texts(&mut engine, "fcu"), ["行", "云", "去"]);
    engine.clear();
    assert_eq!(type_keys(&mut engine, "fcuu"), "去");
    let mut fixed = ranked_engine(table, 3);
    assert_eq!(wubi_texts(&mut fixed, "fcu")[0], "云");
    for first in ["云端", "雲"] {
        let mut engine = ranked_engine(&format!("{first}\tfcu\t100001\n去\tfcu\t100000\n"), 2);
        assert_eq!(wubi_texts(&mut engine, "fcu")[0], first);
    }
}

#[test]
fn emoji_leave_four_places_for_text_and_do_not_repeat_per_word() {
    for mixed in [false, true] {
        let mut engine = ranked_engine(
            "去\tfcu\t695\n支\tfcu\t230\n云\tfcu\t169\n支部\tfcuk\t100\n",
            2,
        )
        .with_emoji(EmojiTable::parse("云\t☁ 🌥\n").unwrap());
        engine.set_phonetic(mixed);
        let texts = wubi_texts(&mut engine, "fcu");
        assert_eq!(&texts[..3], ["去", "支", "云"]);
        assert_eq!(texts[4], "☁");
        assert!(!texts.iter().any(|t| t == "🌥"));
        engine.set_emoji_candidates(false);
        assert!(!wubi_texts(&mut engine, "fcu").contains(&"☁".to_owned()));
    }
}

#[test]
fn a_personal_word_can_overtake_large_table_frequencies() {
    let learner = WordLearner {
        dictionary: Some(Dictionary::parse("云端\tfcu\t100\n").unwrap()),
        ..WordLearner::default()
    };
    let mut engine = ranked_engine("去\tfcu\t695000000\n", 2).with_learner(Box::new(learner));
    assert_eq!(wubi_texts(&mut engine, "fcu"), ["去", "云端"]);
    for _ in 0..12 {
        engine
            .learner_mut()
            .record_choice("fcu", "云端", ChoicePosition::SentenceStart);
    }
    assert_eq!(wubi_texts(&mut engine, "fcu")[0], "云端");
}

#[test]
fn another_emoji_for_the_same_word_is_available_after_the_first_nine_slots() {
    let mut engine = ranked_engine(
        "云\tfcu\t90\n去\tfcu\t80\n支\tfcu\t70\n行\tfcu\t60\n支部\tfcuk\t50\n云端\tfcua\t40\n云层\tfcub\t30\n云朵\tfcuc\t20\n",
        2,
    ).with_emoji(EmojiTable::parse("云\t☁ 🌥\n").unwrap());
    let texts = wubi_texts(&mut engine, "fcu");
    assert_eq!(texts[4], "☁");
    assert_eq!(texts[9], "🌥");
}
