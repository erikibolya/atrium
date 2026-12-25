#!/usr/bin/python3
"""Loopback-only test server, or launch real OpenCode with the offline issuer."""
import base64
import json
import os
from pathlib import Path
import sys
import time
from http.server import BaseHTTPRequestHandler, HTTPServer

if sys.argv[1:] == ["--version"]:
    print("2.5.1")
    sys.exit(0)

assert sys.argv[1:5] == ["serve", "--hostname", "127.0.0.1", "--port"]
password = os.environ["OPENCODE_SERVER_PASSWORD"]
assert not any(k in os.environ for k in ("ANTHROPIC_API_KEY", "DEEPSEEK_API_KEY", "OPENAI_API_KEY"))
store = Path(os.environ["OPENCODE_DB"])
issuer = Path(__file__).parent / "issuer"
login = Path.cwd().name == "openai-login"
if login:
    config = json.loads(os.environ["OPENCODE_CONFIG_CONTENT"])
    assert config["plugins"][0]["package"].startswith(Path.cwd().as_uri() + "/")
    assert os.environ["OPENCODE_DISABLE_PROJECT_CONFIG"] == "true"
    assert Path.cwd() in store.parents
    assert not (Path(os.environ["OPENCODE_CONFIG_DIR"]) / "auth.json").exists()
    if issuer.exists():
        config["plugins"].append({"package": issuer.as_uri() + "/"})
        os.environ["OPENCODE_CONFIG_CONTENT"] = json.dumps(config)
if issuer.exists():
    exe = "/opt/atrium/bin/opencode"
    os.execv(exe, [exe, *sys.argv[1:]])


class Fixture(BaseHTTPRequestHandler):
    catalog_reads = 0

    def reply(self, body):
        assert self.headers["authorization"] == "Basic " + base64.b64encode(("opencode:" + password).encode()).decode()
        data = json.dumps(body).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self):
        if self.path == "/api/info":
            return self.reply({"data": {"version": "2.5.1"}})
        if self.path == "/api/credential" and not login:
            return self.reply({"data": [json.loads(store.read_text())] if store.exists() else []})
        if self.path == "/api/session" and not login:
            return self.reply({"data": ["ses_unit"] if (store.parent / "created").exists() else []})
        if self.path.startswith("/api/provider/openai?") and not login:
            return self.reply({"data": {"id": "openai", "settings": {"baseURL": "https://chatgpt.com/backend-api/codex"}}})
        if self.path.startswith("/api/model?location%5Bdirectory%5D=") and not login:
            Fixture.catalog_reads += 1
            if not store.exists() or Fixture.catalog_reads == 1:
                return self.reply({"data": []})
            if Path.cwd().name == "unlisted" and Fixture.catalog_reads >= 3:
                # The final poll may be cut short by the overall preflight deadline.
                time.sleep(1)
                return
            selected = json.loads(store.read_text())["integrationID"]
            if selected == "openai":
                # The provider can be ready before the project has the selected model
                # and before OAuth replaces the model's API endpoint.
                model = {"id": "gpt-6.2-astra", "providerID": selected, "enabled": True,
                         "settings": {"baseURL": "https://chatgpt.com/backend-api/codex"}}
                if Fixture.catalog_reads == 2:
                    return self.reply({"data": [{**model, "id": "gpt-6-astra"}, {**model, "enabled": False}]})
                if Fixture.catalog_reads == 3:
                    return self.reply({"data": [{**model, "settings": {"baseURL": "https://api.openai.com/v1"}}]})
            else:
                model = {"id": "deepseek-flash", "providerID": selected, "enabled": True}
            (store.parent / "model-confirmed").touch()
            return self.reply({"data": [model]})
        assert login and self.path == "/api/integration/openai/connect/oauth/attempt_1"
        store.write_text("completed")
        self.reply({"data": {"status": "complete"}})

    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        if not login and self.path == "/api/credential":
            assert body["activate"] and not body["value"].get("refresh")
            body["active"] = True
            store.write_text(json.dumps(body))
            return self.reply({"data": body})
        if not login and self.path.startswith("/api/session"):
            assert store.exists()
            assert (store.parent / "model-confirmed").is_file()
            (store.parent / "created").touch()
            return self.reply({"data": {"id": "ses_unit"}})
        assert login
        if self.path == "/api/rpc/atrium-login/access":
            result = {"state": "required"}
            if store.exists():
                result = {"state": "ready", "access": "renewed", "expires": 9876543210000, "connection": "fixture"}
            return self.reply({"output": result})
        assert self.path == "/api/integration/openai/connect/oauth" and body == {"methodID": "chatgpt-headless"}
        self.reply({"data": {"mode": "auto", "url": "https://auth.openai.com/codex/device",
                             "instructions": "Enter code: ABCD-1234", "attemptID": "attempt_1"}})


HTTPServer(("127.0.0.1", int(sys.argv[5])), Fixture).serve_forever()
