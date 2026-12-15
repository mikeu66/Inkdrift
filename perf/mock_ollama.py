"""Zero-latency stand-in for Ollama's HTTP API.

Lets the harness measure the app's own AI request overhead (IPC, validation,
HTTP client, JSON handling) with the model's generation time removed.

    python3 perf/mock_ollama.py 11435
"""
import json
import sys
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

REPLY = json.dumps({
    "model": "mock",
    "message": {"role": "assistant", "content": "What is the single most important goal for this project?"},
    "done": True,
}).encode()
# Requests with a JSON-schema `format` (action items, subtasks) get an array.
JSON_REPLY = json.dumps({
    "model": "mock",
    "message": {"role": "assistant", "content": json.dumps([
        {"text": "Sketch the data model", "hoursNeeded": 2},
        {"text": "Build the recipe list view", "hoursNeeded": 4},
        {"text": "Add search", "hoursNeeded": 3},
    ])},
    "done": True,
}).encode()
TAGS = json.dumps({"models": [{"name": "mock:latest"}]}).encode()


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    disable_nagle_algorithm = True  # otherwise headers+body hit a 40 ms delayed-ACK stall

    def _send(self, body):
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        self._send(TAGS)

    def do_POST(self):
        body = self.rfile.read(int(self.headers.get("Content-Length", 0)))
        try:
            wants_json = "format" in json.loads(body or b"{}")
        except ValueError:
            wants_json = False
        self._send(JSON_REPLY if wants_json else REPLY)

    def log_message(self, *args):
        pass


def serve(port):
    server = ThreadingHTTPServer(("127.0.0.1", port), Handler)
    server.serve_forever()


if __name__ == "__main__":
    serve(int(sys.argv[1]) if len(sys.argv) > 1 else 11435)
