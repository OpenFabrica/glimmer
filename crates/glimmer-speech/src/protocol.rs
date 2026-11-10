//! SAMI Protobuf 的有限兼容边界；字段号来自豆包 1010005 原包 serializer。

use crate::SpeechError;

const MAX_MESSAGE: usize = 4 * 1024 * 1024;

fn varint(mut n: u64, output: &mut Vec<u8>) {
    while n >= 128 {
        output.push(n as u8 | 128);
        n >>= 7;
    }
    output.push(n as u8);
}

pub(crate) fn request(event: &str, task: &str, app: &str, payload: &[u8], audio: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    for (number, value) in [
        (2, app.as_bytes()),
        (3, b"ASR"),
        (5, event.as_bytes()),
        (6, payload),
        (7, audio),
        (8, task.as_bytes()),
    ] {
        if !value.is_empty() {
            varint(number << 3 | 2, &mut out);
            varint(value.len() as u64, &mut out);
            out.extend_from_slice(value);
        }
    }
    out
}

/// 回复只保留会话处理需要的字段，未知合法字段跳过。
pub(crate) struct Response {
    pub task: String,

    pub event: String,

    pub code: u64,

    pub payload: Vec<u8>,
}

fn read_varint(input: &mut &[u8]) -> Result<u64, SpeechError> {
    let mut value = 0;
    for shift in (0..70).step_by(7) {
        let (&byte, rest) = input.split_first().ok_or(SpeechError::Protocol)?;
        *input = rest;
        if shift == 63 && byte > 1 {
            return Err(SpeechError::Protocol);
        }
        value |= u64::from(byte & 127) << shift;
        if byte < 128 {
            return Ok(value);
        }
    }
    Err(SpeechError::Protocol)
}

impl Response {
    pub fn decode(mut data: &[u8]) -> Result<Self, SpeechError> {
        if data.len() > MAX_MESSAGE {
            return Err(SpeechError::Protocol);
        }
        let mut out = Self {
            task: String::new(),
            event: String::new(),
            code: 0,
            payload: Vec::new(),
        };
        while !data.is_empty() {
            let tag = read_varint(&mut data)?;
            let number = tag >> 3;
            if number == 0 || number >= 1 << 29 {
                return Err(SpeechError::Protocol);
            }
            let wire = tag & 7;
            if wire == 0 {
                let value = read_varint(&mut data)?;
                if number == 5 {
                    out.code = value;
                }
                continue;
            }
            let len = match wire {
                2 => usize::try_from(read_varint(&mut data)?).map_err(|_| SpeechError::Protocol)?,
                1 => 8,
                5 => 4,
                _ => return Err(SpeechError::Protocol),
            };
            let value = data.get(..len).ok_or(SpeechError::Protocol)?;
            data = &data[len..];
            if wire == 2 {
                match number {
                    1 => {
                        out.task = std::str::from_utf8(value)
                            .map_err(|_| SpeechError::Protocol)?
                            .to_owned()
                    }
                    4 => {
                        out.event = std::str::from_utf8(value)
                            .map_err(|_| SpeechError::Protocol)?
                            .to_owned()
                    }
                    7 => out.payload = value.to_vec(),
                    _ => {}
                }
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_real_auth_rejection() {
        let mut data = vec![0x22, 13];
        data.extend_from_slice(b"SessionFailed");
        data.extend_from_slice(&[0x28, 0xc1, 0xce, 0x95, 0x13]);
        let result = Response::decode(&data).unwrap();
        assert_eq!(result.code, 40200001);
        assert_eq!(result.event, "SessionFailed");
    }

    #[test]
    fn rejects_truncated_overflow_and_invalid_fields() {
        for data in [
            &b"\x80"[..],
            b"\x00",
            b"\x0a\x02x",
            b"\x08\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff",
        ] {
            assert!(Response::decode(data).is_err());
        }
    }
}
