"""豆包 1010005 内 SAMI ASR 的 Protobuf 消息；仅用于兼容性实验。"""

from dataclasses import dataclass

MAX_MESSAGE = 4 * 1024 * 1024


def varint(value: int) -> bytes:
    """编码非负 uint64；非法范围报 ValueError。"""
    if not 0 <= value <= 0xFFFFFFFFFFFFFFFF:
        raise ValueError("invalid uint64")
    result = bytearray()
    while value >= 128:
        result.append((value & 127) | 128)
        value >>= 7
    result.append(value)
    return bytes(result)


def encode_request(
    event: str,
    task_id: str,
    *,
    app_key: str = "",
    token: str = "",
    payload: str = "",
    audio: bytes = b"",
    session_id: str = "",
) -> bytes:
    """按原包 serializer 的字段号编码；audio 是原始二进制字段 7。"""
    fields = {
        1: token.encode(),
        2: app_key.encode(),
        3: b"ASR",
        5: event.encode(),
        6: payload.encode(),
        7: audio,
        8: task_id.encode(),
        10: session_id.encode(),
    }
    result = b"".join(
        varint(number << 3 | 2) + varint(len(value)) + value
        for number, value in fields.items()
        if value
    )
    if len(result) > MAX_MESSAGE:
        raise ValueError("request too large")
    return result


def decode_fields(data: bytes) -> dict[int, bytes | int]:
    """读有界 Protobuf；保留未知字段，拒绝截断、溢出和非法 wire type。"""
    if len(data) > MAX_MESSAGE:
        raise ValueError("response too large")
    offset = 0

    def read_varint() -> int:
        nonlocal offset
        result = 0
        for shift in range(0, 70, 7):
            if offset >= len(data):
                raise ValueError("truncated varint")
            value = data[offset]
            offset += 1
            if shift == 63 and value > 1:
                raise ValueError("uint64 overflow")
            result |= (value & 127) << shift
            if value < 128:
                return result
        raise ValueError("uint64 overflow")

    fields: dict[int, bytes | int] = {}
    while offset < len(data):
        tag = read_varint()
        number, wire = tag >> 3, tag & 7
        if not 1 <= number < 1 << 29:
            raise ValueError("invalid field number")
        if wire == 0:
            fields[number] = read_varint()
            continue
        if wire == 2:
            length = read_varint()
        elif wire in (1, 5):
            length = 8 if wire == 1 else 4
        else:
            raise ValueError("unsupported wire type")
        end = offset + length
        if end > len(data):
            raise ValueError("truncated field")
        fields[number] = data[offset:end]
        offset = end
    return fields


@dataclass(frozen=True)
class Response:
    """字段名来自原包 WebSocketResponse 的 serializer 与真实响应。"""

    task_id: str
    event: str
    status_code: int
    status_text: str
    payload: str
    session_id: str

    @classmethod
    def decode(cls, data: bytes) -> "Response":
        fields = decode_fields(data)

        def text(number: int) -> str:
            value = fields.get(number, b"")
            if not isinstance(value, bytes):
                raise ValueError("wrong response field type")
            return value.decode("utf-8")

        code = fields.get(5, 0)
        if not isinstance(code, int):
            raise ValueError("wrong status type")
        return cls(text(1), text(4), code, text(6), text(7), text(10))
