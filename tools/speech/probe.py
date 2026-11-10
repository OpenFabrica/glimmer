# /// script
# requires-python = ">=3.11"
# dependencies = ["websocket-client==1.9.0"]
# ///
"""独立测试私有 ASR：凭证只从本机 JSON 文件读取，输出不含请求头。"""

import argparse
import json
from pathlib import Path
import queue
import threading
import time
import uuid
import wave
from urllib.parse import urlencode, urlsplit, urlunsplit

import websocket

from protocol import Response, encode_request

DEFAULT_ENDPOINT = "wss://frontier-audio-ime-ws.doubao.com/ocean/api/v1/ws"
SUCCESS = 20000000


def load_auth(path: Path | None) -> dict:
    """读取权限为当前用户私有的配置；不把凭证写进仓库或异常。"""
    if path is None:
        return {}
    if path.stat().st_mode & 0o077:
        raise ValueError("auth file must be readable only by its owner (chmod 600)")
    auth = json.loads(path.read_text())
    if not isinstance(auth, dict):
        raise ValueError("auth file must be an object")
    for name in ("headers", "query"):
        values = auth.get(name, {})
        if not isinstance(values, dict) or not all(
            isinstance(k, str) and isinstance(v, str)
            and "\r" not in k + v and "\n" not in k + v
            for k, v in values.items()
        ):
            raise ValueError("invalid auth fields")
    return auth


def read_audio(path: Path) -> tuple[dict, bytes]:
    """只接受短 PCM16 单声道 WAV；明确拒绝不兼容音频，不静默重采样。"""
    with wave.open(str(path), "rb") as source:
        if source.getsampwidth() != 2 or source.getnchannels() != 1:
            raise ValueError("audio must be 16-bit mono PCM WAV")
        if source.getcomptype() != "NONE" or source.getframerate() != 16000:
            raise ValueError("audio must be uncompressed PCM at 16000 Hz")
        duration = source.getnframes() / source.getframerate()
        if not 0 < duration <= 30:
            raise ValueError("test audio duration must be 0..30 seconds")
        pcm = source.readframes(source.getnframes())
        if len(pcm) != source.getnframes() * 2:
            raise ValueError("truncated WAV")
    return {"format": "pcm", "sample_rate": 16000, "channel": 1}, pcm


def run(args: argparse.Namespace) -> int:
    auth = load_auth(args.auth_file)
    endpoint = urlsplit(args.endpoint)
    if endpoint.scheme != "wss" or endpoint.username or endpoint.password or endpoint.query:
        raise ValueError("endpoint must be a wss URL without credentials or query")
    audio_config, pcm = read_audio(args.audio) if args.audio else ({}, b"")
    query = urlencode(auth.get("query", {}))
    url = urlunsplit((endpoint.scheme, endpoint.netloc, endpoint.path, query, ""))
    headers = {"proto-version": "v2", "sdk-version": "2", **auth.get("headers", {})}
    ws = websocket.create_connection(url, timeout=10, header=headers, suppress_origin=True)
    started = time.monotonic()
    task_id = str(uuid.uuid4())
    session_id = str(uuid.uuid4())
    print(json.dumps({"event": "connected", "endpoint": args.endpoint}), flush=True)

    def send(event: str, *, payload: str = "", audio: bytes = b"") -> None:
        ws.send_binary(encode_request(
            event, task_id, app_key=auth.get("app_key", ""),
            token=auth.get("token", ""), payload=payload, audio=audio,
            session_id=session_id,
        ))

    def receive() -> Response:
        while True:
            opcode, data = ws.recv_data()
            if opcode == websocket.ABNF.OPCODE_CLOSE:
                raise ValueError("server closed the connection")
            if opcode == websocket.ABNF.OPCODE_BINARY:
                result = Response.decode(data)
                if result.task_id and result.task_id != task_id:
                    continue
                payload = json.loads(result.payload) if result.payload else {}
                # 服务的 extra 可能含 client_ip、追踪 ID；终端只显示转写和公开延迟指标。
                public = {"results": payload.get("results")} if payload.get("results") else {}
                extra = payload.get("extra", {})
                public.update({k: extra[k] for k in ("lastpkt_twopass_latency", "lastpkt_latency") if k in extra})
                print(json.dumps({
                    "event": result.event, "code": result.status_code,
                    "elapsed_ms": round((time.monotonic() - started) * 1000),
                    "message": result.status_text, "payload": public,
                }, ensure_ascii=False), flush=True)
                return result

    def expect(event: str) -> bool:
        result = receive()
        return result.event == event and result.status_code == SUCCESS

    try:
        send("StartTask")
        if not expect("TaskStarted"):
            return 2
        if not args.audio:
            send("FinishTask")
            return 0 if expect("TaskFinished") else 2
        payload = {
            "audio_config": audio_config,
            "asr_params": {"enable_asr_twopass": True},
            **auth.get("session_payload", {}),
        }
        send("StartSession", payload=json.dumps(payload, ensure_ascii=False))
        if not expect("SessionStarted"):
            return 2
        results: queue.Queue[Response | Exception] = queue.Queue()

        def reader() -> None:
            try:
                while True:
                    result = receive()
                    results.put(result)
                    if result.event in ("SessionFinished", "SessionFailed", "TaskFailed"):
                        break
            except Exception as error:
                results.put(error)

        worker = threading.Thread(target=reader, daemon=True)
        worker.start()
        audio_started = time.monotonic()
        # 20 ms 的 16 kHz PCM16 帧；按真实音频时长送，避免把整段突发成一个巨帧。
        for offset in range(0, len(pcm), 640):
            send("TaskRequest", audio=pcm[offset:offset + 640])
            deadline = audio_started + min(offset + 640, len(pcm)) / 32000
            time.sleep(max(0, deadline - time.monotonic()))
        send("FinishSession")
        deadline = time.monotonic() + 15
        while time.monotonic() < deadline:
            result = results.get(timeout=max(0.01, deadline - time.monotonic()))
            if isinstance(result, Exception):
                raise ValueError("ASR receive failed") from None
            if result.status_code not in (0, SUCCESS):
                return 2
            if result.event == "SessionFinished":
                return 0
        raise ValueError("ASR final result timed out")
    finally:
        ws.close()


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--endpoint", default=DEFAULT_ENDPOINT)
    parser.add_argument("--auth-file", type=Path)
    parser.add_argument("--audio", type=Path, help="16 kHz 单声道 PCM16 WAV，最长 30 秒")
    args = parser.parse_args()
    try:
        return run(args)
    except (ValueError, OSError, queue.Empty, websocket.WebSocketException):
        # 第三方异常可能含 URL、查询参数或请求头，不能直接打印。
        print(json.dumps({"event": "probe_failed", "message": "配置、连接、协议或等待失败；未输出凭证"}, ensure_ascii=False))
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
