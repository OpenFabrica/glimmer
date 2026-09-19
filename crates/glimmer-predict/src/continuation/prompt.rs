//! 续写的提示词与回复解析。

use serde::{Deserialize, Serialize};

pub const SYSTEM_PROMPT: &str = "你是中文输入法的下文联想。用户刚打完一段字、还没有敲下一个键，你要猜用户紧接着最可能打出的文字。\n\
规则：\n\
- 只写接在 before 后面的新内容，不要重复 before 里已有的字，不要解释。\n\
- 给 count 条不同的续写，按可能性从高到低排；各条的开头两个字要互不相同。\n\
- 每条 2 到 max_chars 个字；该出标点就写标点；语气、用词跟着 before 走（聊天就口语，写文档就书面）。\n\
输出严格的 JSON：{\"items\":[\"续写一\",\"续写二\",\"续写三\"]}。";

#[derive(Serialize)]
struct UserMessage<'a> {
    before: &'a str,

    count: usize,

    max_chars: usize,
}

pub fn user_prompt(before: &str, count: usize, max_chars: usize) -> String {
    serde_json::to_string(&UserMessage {
        before,
        count,
        max_chars,
    })
    .unwrap_or_default()
}

#[derive(Deserialize)]
struct RawReply {
    #[serde(default)]
    items: Vec<String>,
}

/// 解析回复：去掉空的与重复的；模型把前文的尾巴又抄了一遍的，把抄的那段剥掉；每条截到 `max_chars` 个字，最多 `count` 条。
/// 不是合法 JSON 就当没有。
pub fn parse_reply(content: &str, before: &str, count: usize, max_chars: usize) -> Vec<String> {
    let Ok(reply) = serde_json::from_str::<RawReply>(content.trim()) else {
        return Vec::new();
    };
    let mut out: Vec<String> = Vec::with_capacity(count);
    for item in reply.items {
        let text: String = strip_echo(item.trim(), before)
            .chars()
            .take(max_chars)
            .collect();
        if text.is_empty() || out.contains(&text) {
            continue;
        }
        out.push(text);
        if out.len() == count {
            break;
        }
    }
    out
}

/// `item` 的开头如果是 `before` 的结尾（模型从前文里接着抄），去掉重叠的那段；取最长的重叠，至少两个字才算。
fn strip_echo<'a>(item: &'a str, before: &str) -> &'a str {
    let mut best = 0;
    for (end, _) in item.char_indices().skip(2).chain([(item.len(), ' ')]) {
        if before.ends_with(&item[..end]) {
            best = end;
        }
    }
    &item[best..]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_prompt_is_a_json_object() {
        assert_eq!(
            user_prompt("今天\"下午\"", 3, 12),
            r#"{"before":"今天\"下午\"","count":3,"max_chars":12}"#
        );
    }

    #[test]
    fn parse_reply_dedups_truncates_and_limits() {
        let content =
            r#" {"items":["我们开会","", "我们开会", "一二三四五六七八九十", "再说", "多的"]} "#;
        assert_eq!(
            parse_reply(content, "下午", 3, 4),
            ["我们开会", "一二三四", "再说"]
        );
        assert!(parse_reply("抱歉，我不能", "下午", 3, 4).is_empty());
        assert!(parse_reply(r#"{"other":1}"#, "下午", 3, 4).is_empty());
    }

    #[test]
    fn echoed_tail_of_the_context_is_stripped() {
        assert_eq!(strip_echo("下午我们开会", "今天下午"), "我们开会");
        assert_eq!(strip_echo("今天下午", "今天下午"), "");
        // 只重叠一个字不算抄（「的」这类字接着用很正常）
        assert_eq!(strip_echo("午饭", "今天下午"), "午饭");
        assert_eq!(strip_echo("我们", "今天下午"), "我们");
    }
}
