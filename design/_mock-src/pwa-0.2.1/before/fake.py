#!/usr/bin/env python3
"""Servidor OpenAI-compatible guionizado (stdlib) para capturar el grafo ACTUAL con una sesión parecida a la del mock."""
import json, sys, time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
READS = ["stats.py","test_stats.py","report.py","utils.py","config.py","cli.py","io_helpers.py","README.md","setup.cfg","conftest.py","fmt.py","version.py"]
BAD = {"path":"stats.py","old_text":"    return sum(values)/len(values)\n","new_text":"    if not values:\n        return None\n    return sum(values) / len(values)\n"}
GOOD = {"path":"stats.py","old_text":"    return sum(values) / len(values)\n","new_text":"    if not values:\n        return None\n    return sum(values) / len(values)\n"}
STEPS = [("Looking for the callers of average().", "fs_read", {"path": p}) for p in READS]
STEPS += [("Re-reading the test before editing.", "fs_read", {"path": "test_stats.py"}),
          ("Guarding the empty case in average().", "fs_edit", BAD),
          ("old_text did not match; retrying with the exact line.", "fs_edit", GOOD),
          ("report.py should send the sample size too.", "fs_edit", {"path":"report.py","old_text":"payload = {\"mean\": average(values)}","new_text":"payload = {\"mean\": average(values), \"n\": len(values)}"})]
def last_user(msgs):
    i = 0
    for k, m in enumerate(msgs):
        if m.get("role") == "user": i = k
    return i
class H(BaseHTTPRequestHandler):
    def log_message(self, f, *a): sys.stderr.write("[fake] " + f % a + "\n")
    def do_GET(self):
        self.send_response(200); self.end_headers(); self.wfile.write(b"ok")
    def do_POST(self):
        n = int(self.headers.get("Content-Length", 0)); body = json.loads(self.rfile.read(n) or b"{}")
        msgs = body.get("messages", []); tail = msgs[last_user(msgs):]
        step = len([m for m in tail if m.get("role") == "tool"])
        self.send_response(200); self.send_header("Content-Type", "text/event-stream"); self.end_headers()
        def send(delta, fin=None):
            self.wfile.write(("data: " + json.dumps({"id":"c","object":"chat.completion.chunk","model":"demo-model","choices":[{"index":0,"delta":delta,"finish_reason":fin}]}) + "\n\n").encode()); self.wfile.flush()
        send({"role":"assistant","content":""})
        if step < len(STEPS):
            text, name, args = STEPS[step]
            send({"content": text + " "}); a = json.dumps(args)
            send({"tool_calls":[{"index":0,"id":"call_%d" % time.time_ns(),"type":"function","function":{"name":name,"arguments":""}}]})
            send({"tool_calls":[{"index":0,"function":{"arguments":a}}]}); send({}, "tool_calls")
        else:
            send({"content":"Done."}); send({}, "stop")
        self.wfile.write(b'data: {"id":"c","object":"chat.completion.chunk","model":"demo-model","choices":[],"usage":{"prompt_tokens":900,"completion_tokens":60,"total_tokens":960}}\n\ndata: [DONE]\n\n'); self.wfile.flush()
ThreadingHTTPServer(("127.0.0.1", int(sys.argv[1])), H).serve_forever()
