//! 长串局部编辑的范围、偏移与原样保护。

use super::{Edit, MAX_LOCAL_LETTERS, local_candidates};

const CORRECT: &str = "womenxuyaotigaoshuruzhunquelv";

#[test]
fn recovers_each_edit_kind_with_global_offsets() {
    let index = 23;
    let mut cases = Vec::new();
    let mut value = CORRECT.as_bytes().to_vec();
    value[index] = b'v';
    cases.push(String::from_utf8(value).unwrap());
    let mut value = CORRECT.as_bytes().to_vec();
    value.insert(index, b'v');
    cases.push(String::from_utf8(value).unwrap());
    let mut value = CORRECT.as_bytes().to_vec();
    value.remove(index);
    cases.push(String::from_utf8(value).unwrap());
    let mut value = CORRECT.as_bytes().to_vec();
    value.swap(index, index + 1);
    cases.push(String::from_utf8(value).unwrap());
    for typed in cases {
        let found = local_candidates(&typed);
        if crate::parser::is_fully_segmentable(&typed) {
            assert!(found.is_empty(), "原样合法时不介入：{typed}");
            continue;
        }
        let repair = found.iter().find(|c| c.corrected == CORRECT).expect(&typed);
        assert_eq!(repair.edit.to_original(CORRECT.len()), typed.len());
        assert!(repair.segmentation.incomplete_count() == 0);
        assert!(matches!(
            repair.edit,
            Edit::Substitute { index: 23, .. }
                | Edit::Delete { index: 23, .. }
                | Edit::Insert { index: 23 }
                | Edit::Transpose { index: 23, .. }
        ));
    }
}

#[test]
fn valid_long_input_and_non_pinyin_are_unchanged() {
    for text in [
        CORRECT,
        "women'xuyaotigaoshuruzhunquelv",
        "我们需要提高输入准确率",
    ] {
        assert!(local_candidates(text).is_empty());
    }
    assert!(local_candidates(&"a".repeat(MAX_LOCAL_LETTERS + 1)).is_empty());
}
