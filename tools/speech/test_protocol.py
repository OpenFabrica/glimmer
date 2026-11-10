"""来自真实服务响应的协议回归，以及截断输入的失败语义。"""

import unittest

from protocol import Response, decode_fields, encode_request, varint


class ProtocolTests(unittest.TestCase):
    def test_real_auth_failure(self):
        message = bytes.fromhex(
            "220d53657373696f6e4661696c656428c1ce9513"
            "322673657373696f6e20617574682c20757365724944206f7220617070494420697320656d707479"
        )
        response = Response.decode(message)
        self.assertEqual(response.event, "SessionFailed")
        self.assertEqual(response.status_code, 40200001)
        self.assertEqual(response.status_text, "session auth, userID or appID is empty")

    def test_binary_audio_and_identity_are_separate_fields(self):
        fields = decode_fields(
            encode_request(
                "TaskRequest", "task", app_key="app", token="credential",
                audio=b"\x00\xff\x80", session_id="session",
            )
        )
        self.assertEqual(fields[1], b"credential")
        self.assertEqual(fields[2], b"app")
        self.assertEqual(fields[3], b"ASR")
        self.assertEqual(fields[5], b"TaskRequest")
        self.assertEqual(fields[7], b"\x00\xff\x80")
        self.assertEqual(fields[8], b"task")
        self.assertEqual(fields[10], b"session")

    def test_unknown_fixed_fields_do_not_break_response(self):
        data = bytes([12 << 3 | 5]) + b"1234" + bytes([13 << 3 | 1]) + b"12345678"
        self.assertEqual(Response.decode(data).status_code, 0)

    def test_malformed_packets(self):
        for data in [b"\x00", b"\x80", b"\x0a\x02x", b"\x0b", b"\x08" + b"\xff" * 10]:
            with self.subTest(data=data), self.assertRaises(ValueError):
                Response.decode(data)
        with self.assertRaises(ValueError):
            varint(-1)
        with self.assertRaises(ValueError):
            varint(1 << 64)


if __name__ == "__main__":
    unittest.main()
