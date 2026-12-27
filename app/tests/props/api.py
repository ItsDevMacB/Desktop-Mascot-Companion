"""A pretend API for Claude Code: it takes its time to answer, so that there is something to watch.

api.py PORT SECONDS. If "permiso" is anywhere in the talk, it asks to write a file.
"""
import http.server
import json
import sys
import time

PORT, SECONDS = int(sys.argv[1]), float(sys.argv[2])
NOTE = {"file_path": "nota.txt", "content": "hola"}


class Api(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *_):
        pass

    def give(self, answer):
        body = json.dumps(answer).encode()
        self.send_response(200)
        self.send_header("content-type", "application/json")
        self.send_header("content-length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        self.give({})

    def do_POST(self):
        asked = json.loads(self.rfile.read(int(self.headers.get("content-length") or 0)) or "{}")
        message = {
            "id": "msg_1", "type": "message", "role": "assistant", "model": asked.get("model"), "content": [],
            "stop_reason": None, "stop_sequence": None, "usage": {"input_tokens": 10, "output_tokens": 1},
        }
        if "/v1/messages" not in self.path:
            self.give({})
        elif "count_tokens" in self.path:
            self.give({"input_tokens": 10})
        elif not asked.get("stream"):
            self.give({**message, "content": [{"type": "text", "text": "ok"}], "stop_reason": "end_turn"})
        else:
            self.talk(message, asked)

    def say(self, kind, **more):
        self.wfile.write(f"event: {kind}\ndata: {json.dumps({'type': kind, **more})}\n\n".encode())
        self.wfile.flush()

    def talk(self, message, asked):
        """Word by word. A tool is only asked for once."""
        so_far = json.dumps(asked.get("messages", []))
        wants_tool = "permiso" in so_far and "tool_result" not in so_far and bool(asked.get("tools"))
        self.send_response(200)
        self.send_header("content-type", "text/event-stream")
        self.send_header("connection", "close")
        self.end_headers()
        self.say("message_start", message=message)
        self.say("content_block_start", index=0, content_block={"type": "text", "text": ""})
        words = int(SECONDS * 2)
        for _ in range(words):
            self.say("content_block_delta", index=0, delta={"type": "text_delta", "text": "la "})
            time.sleep(0.5)
        self.say("content_block_stop", index=0)
        if wants_tool:
            tool = {"type": "tool_use", "id": "toolu_1", "name": "Write", "input": {}}
            self.say("content_block_start", index=1, content_block=tool)
            self.say("content_block_delta", index=1, delta={"type": "input_json_delta", "partial_json": json.dumps(NOTE)})
            self.say("content_block_stop", index=1)
        end = {"stop_reason": "tool_use" if wants_tool else "end_turn", "stop_sequence": None}
        self.say("message_delta", delta=end, usage={"output_tokens": words})
        self.say("message_stop")
        self.close_connection = True


http.server.ThreadingHTTPServer(("127.0.0.1", PORT), Api).serve_forever()
