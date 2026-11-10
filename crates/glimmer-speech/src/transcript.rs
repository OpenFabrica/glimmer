//! 只读服务端的格式化结果；两遍识别会修订起点，按音频区间替换重叠草稿。

use std::collections::BTreeMap;

use serde_json::Value;

use crate::SpeechError;
use crate::segment::Segment;

#[derive(Default)]
pub(crate) struct Transcript {
    segments: BTreeMap<u64, Segment>,
}

impl Transcript {
    pub fn update(&mut self, payload: &[u8]) -> Result<Option<String>, SpeechError> {
        if payload.is_empty() {
            return Ok(None);
        }
        let value: Value = serde_json::from_slice(payload).map_err(|_| SpeechError::Protocol)?;
        let Some(result) = value
            .get("results")
            .and_then(Value::as_array)
            .and_then(|a| a.first())
        else {
            return Ok(None);
        };
        let Some(text) = result
            .get("text")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
        else {
            return Ok(None);
        };
        let time = result
            .get("start_time")
            .and_then(Value::as_f64)
            .unwrap_or(0.0);
        let end = result
            .get("end_time")
            .and_then(Value::as_f64)
            .unwrap_or(time);
        if !time.is_finite()
            || !(0.0..=120.0).contains(&time)
            || !end.is_finite()
            || !(time..=120.0).contains(&end)
        {
            return Err(SpeechError::Protocol);
        }
        let start = (time * 1000.0).round() as u64;
        let end = (end * 1000.0).round() as u64;
        // 边界相接的片段保留；同一起点或区间重叠说明是在修订同一段音频。
        self.segments.retain(|old_start, old| {
            *old_start != start && (old.end <= start || *old_start >= end)
        });
        self.segments.insert(
            start,
            Segment {
                end,
                text: text.to_owned(),
            },
        );
        Ok(Some(self.text()))
    }

    pub fn text(&self) -> String {
        self.segments
            .values()
            .map(|segment| segment.text.as_str())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn revised_timestamp_replaces_the_same_spoken_audio() {
        let mut transcript = Transcript::default();
        transcript.update("{\"results\":[{\"text\":\"你好，你能做什么\",\"start_time\":1.772,\"end_time\":4.582}]}".as_bytes()).unwrap();
        transcript.update("{\"results\":[{\"text\":\"你好，你能做什么？\",\"start_time\":0,\"end_time\":5.00325,\"is_vad_finished\":true}]}".as_bytes()).unwrap();
        assert_eq!(transcript.text(), "你好，你能做什么？");
    }

    #[test]
    fn intentional_repetition_in_distinct_audio_intervals_is_preserved() {
        let mut transcript = Transcript::default();
        for start in [0, 1] {
            let payload = serde_json::json!({"results":[{"text":"你好。","start_time":start,"end_time":start+1}]});
            transcript.update(payload.to_string().as_bytes()).unwrap();
        }
        assert_eq!(transcript.text(), "你好。你好。");
    }

    #[test]
    fn two_pass_replaces_draft_without_duplicating_raw_variant() {
        let mut transcript = Transcript::default();
        transcript
            .update(br#"{"results":[{"text":"draft","start_time":0},{"text":"raw"}]}"#)
            .unwrap();
        transcript
            .update(br#"{"results":[{"text":"final","start_time":0,"is_vad_finished":true}]}"#)
            .unwrap();
        transcript
            .update(br#"{"results":[{"text":" second","start_time":2}]}"#)
            .unwrap();
        assert_eq!(transcript.text(), "final second");
        assert_eq!(transcript.update(br#"{"results":null}"#).unwrap(), None);
    }
}
