//! 整句候选的位置：让补全词、让长整词、纠错或补长读法胜出时留下原样读法。

use super::*;

fn first_two_with(
    dictionary: &str,
    input: &str,
    interpolation: Interpolation,
) -> Vec<(String, CandidateKind)> {
    let mut engine = Engine::new(Dictionary::parse(dictionary).unwrap());
    engine.set_interpolation(interpolation);
    engine.set_input(input);
    engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .take(2)
        .map(|c| (c.text, c.kind))
        .collect()
}

fn pair(text: &str, kind: CandidateKind) -> (String, CandidateKind) {
    (text.to_owned(), kind)
}

/// 整句没读到末尾的音节，词级第一是盖住整段输入的四字词：补全词第一、残句第二。
#[test]
fn a_completion_leads_when_the_sentence_leaves_the_tail_unread() {
    let dictionary = "一心\tyi xin\t1000000\n一\tyi\t1000000\n一心一意\tyi xin yi yi\t1000\n";
    assert_eq!(
        first_two_with(dictionary, "yixinyiy", Interpolation::DEFAULT),
        [
            pair("一心一意", CandidateKind::Chinese),
            pair("一心一", CandidateKind::Sentence)
        ]
    );
}

/// 敲的音节整句都读到了：补全词的分够高才让，冷僻的补全词不让，门槛设成负无穷一律不让。
#[test]
fn a_completion_leads_a_fully_read_sentence_only_when_it_scores_higher() {
    let common = "一心\tyi xin\t1000\n一\tyi\t1000\n一心一意\tyi xin yi yi\t5000000\n";
    assert_eq!(
        first_two_with(common, "yixinyi", Interpolation::DEFAULT),
        [
            pair("一心一意", CandidateKind::Chinese),
            pair("一心一", CandidateKind::Sentence)
        ]
    );
    let never = Interpolation {
        completion_margin: f64::NEG_INFINITY,
        ..Interpolation::DEFAULT
    };
    assert_eq!(
        first_two_with(common, "yixinyi", never)[0],
        pair("一心一", CandidateKind::Sentence)
    );
    let rare = "一心\tyi xin\t1000000\n一\tyi\t1000000\n一心一意\tyi xin yi yi\t10\n";
    assert_eq!(
        first_two_with(rare, "yixinyi", Interpolation::DEFAULT)[0],
        pair("一心一", CandidateKind::Sentence)
    );
}

/// 三个字的补全词不让：同码的补全太多，整句照旧第一。
#[test]
fn a_three_character_completion_does_not_lead() {
    let dictionary = "下\txia\t1000000\n一\tyi\t1000000\n下一站\txia yi zhan\t5000000\n";
    assert_eq!(
        first_two_with(dictionary, "xiayiz", Interpolation::DEFAULT)[0],
        pair("下一", CandidateKind::Sentence)
    );
}

/// 四个音节正好是一个词：让位门槛用长词的那个，比三音节以下的宽。
#[test]
fn a_long_whole_word_uses_the_wider_margin() {
    let dictionary =
        "北宫\tbei gong\t1000000\n摄影\tshe ying\t1000000\n杯弓蛇影\tbei gong she ying\t20\n";
    assert_eq!(
        first_two_with(dictionary, "beigongsheying", Interpolation::DEFAULT),
        [
            pair("杯弓蛇影", CandidateKind::Chinese),
            pair("北宫摄影", CandidateKind::Sentence)
        ]
    );
    let narrow = Interpolation {
        whole_long_word_margin: Interpolation::DEFAULT.whole_word_margin,
        ..Interpolation::DEFAULT
    };
    assert_eq!(
        first_two_with(dictionary, "beigongsheying", narrow)[0],
        pair("北宫摄影", CandidateKind::Sentence)
    );
}

/// 最优路径把末尾音节补长（`pin` 读成 `ping`）读成了词库里的词：按敲的原样拼出来的整句留在第二位。
#[test]
fn the_as_typed_sentence_stays_when_a_lengthened_reading_wins() {
    let dictionary = "全\tquan\t1000\n拼\tpin\t1000\n全屏\tquan ping\t5000000\n";
    assert_eq!(
        first_two_with(dictionary, "quanpin", Interpolation::DEFAULT),
        [
            pair("全屏", CandidateKind::Chinese),
            pair("全拼", CandidateKind::Sentence)
        ]
    );
}

/// 敲的拼音本身就是词库里的词时不再另出原样整句。
#[test]
fn no_as_typed_sentence_when_the_input_is_already_a_word() {
    let dictionary =
        "全\tquan\t1000\n拼\tpin\t1000\n全拼\tquan pin\t10\n全屏\tquan ping\t5000000\n";
    let mut engine = Engine::new(Dictionary::parse(dictionary).unwrap());
    engine.set_input("quanpin");
    let items = engine.query().unwrap().candidates.items;
    assert_eq!(items[0].text, "全拼");
    assert_eq!(items.iter().filter(|c| c.text == "全拼").count(), 1);
}
