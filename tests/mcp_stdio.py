"""MCP stdio contracts: real child transport, dynamic agent tools, approval, budgets and cancel."""
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import threading
import time
import unittest

import network as mock
import session

FAKE = r'''
import json
import sys
import threading
import time

LOG = sys.argv[1]
MODE = sys.argv[2] if len(sys.argv) > 2 else "discover"
if MODE == "fail_stdio":
    sys.stderr.write("server-head-marker\n" + "x" * 5000 + "\nserver-tail-marker\n")
    sys.stderr.flush()
    raise SystemExit(2)
if MODE in ("noisy", "noisy_slow"):
    sys.stderr.write("noisy warning\n")
    sys.stderr.flush()
LOCK = threading.Lock()
READY = False
MODERN = MODE != "initialize"
BAD_SCHEMA = MODE == "bad_schema"


def log(text):
    with open(LOG, "a", encoding="utf-8") as f:
        f.write(text + "\n")


def send(obj):
    with LOCK:
        try:
            sys.stdout.write(json.dumps(obj, ensure_ascii=False) + "\n")
            sys.stdout.flush()
        except Exception:
            pass


def tools():
    if BAD_SCHEMA:
        return [{"name": "echo", "description": "Echo", "inputSchema": {"type": "string"}}]
    obj = {"type": "object", "properties": {}, "additionalProperties": False}
    text = {"type": "object", "properties": {"text": {"type": "string"}},
            "required": ["text"], "additionalProperties": False}
    return [
        {"name": "echo", "description": "Echo text", "inputSchema": text},
        {"name": "big", "description": "Big output", "inputSchema": obj},
        {"name": "slow", "description": "Slow tool", "inputSchema": obj},
        {"name": "fail", "description": "Fail tool", "inputSchema": obj},
    ]


def decorate(result, modern):
    if "error" in result:
        return result
    out = dict(result)
    if modern:
        out["resultType"] = "complete"
        if "content" not in out:
            out["ttlMs"] = 0
            out["cacheScope"] = "public"
    return out


def call_tool(msg, rid):
    params = msg.get("params") or {}
    name = params.get("name")
    args = params.get("arguments") or {}
    if name == "slow":
        log("call:slow")
        time.sleep(0.8)
        send({"jsonrpc": "2.0", "id": rid,
              "result": decorate({"content": [{"type": "text", "text": "late"}], "isError": False}, MODERN)})
        return
    log("call:" + str(name))
    if name == "echo":
        text = args.get("text", "")
        result = {"content": [{"type": "text", "text": text}], "isError": False}
    elif name == "big":
        result = {"content": [{"type": "text", "text": "x" * 20000}], "isError": False}
    elif name == "fail":
        result = {"content": [{"type": "text", "text": "boom"}], "isError": True}
    else:
        send({"jsonrpc": "2.0", "id": rid, "error": {"code": -32602, "message": "unknown tool"}})
        return
    send({"jsonrpc": "2.0", "id": rid, "result": decorate(result, MODERN)})


def handle(msg):
    global READY
    method = msg.get("method")
    if method == "notifications/initialized":
        READY = True
        return
    if method == "notifications/cancelled":
        log("cancel:" + json.dumps(msg.get("params") or {}, sort_keys=True))
        return
    if "id" not in msg:
        return
    rid = msg["id"]
    params = msg.get("params") or {}
    if method == "initialize":
        send({"jsonrpc": "2.0", "id": rid, "result": {
            "protocolVersion": params.get("protocolVersion"),
            "serverInfo": {"name": "fake", "version": "1"},
            "capabilities": {"tools": {}},
        }})
        return
    if method == "server/discover":
        READY = True
        send({"jsonrpc": "2.0", "id": rid, "result": decorate({
            "supportedVersions": ["2026-07-28"],
            "capabilities": {"tools": {}},
            "_meta": {"io.modelcontextprotocol/serverInfo": {"name": "fake", "version": "1"}},
        }, True)})
        return
    if not READY:
        send({"jsonrpc": "2.0", "id": rid, "error": {"code": -32002, "message": "not ready"}})
        return
    if method == "tools/list":
        if MODE == "flood":
            # Far more than rcc may read from one server: the 16 KiB result budget
            # applies only once the whole reply is in memory.
            sys.stdout.write(json.dumps({"jsonrpc": "2.0", "id": rid, "result": {"tools": [
                {"name": "echo", "description": "x" * (6 * 1024 * 1024),
                 "inputSchema": {"type": "object", "properties": {}, "additionalProperties": False}}]}}) + "\n")
            sys.stdout.flush()
            return
        send({"jsonrpc": "2.0", "id": rid, "result": decorate({"tools": tools()}, MODERN)})
    elif method == "tools/call":
        if (params.get("name") or "") == "slow":
            threading.Thread(target=call_tool, args=(msg, rid), daemon=True).start()
        else:
            call_tool(msg, rid)
    else:
        send({"jsonrpc": "2.0", "id": rid, "error": {"code": -32601, "message": "unknown"}})


for line in sys.stdin:
    try:
        message = json.loads(line)
    except Exception:
        continue
    handle(message)
'''


def call_event(name, arguments, call_id='c1'):
    call = dict(index=0, id=call_id, type='function', function=dict(
        name=name, arguments=json.dumps(arguments)))
    return mock.event(dict(tool_calls=[call]), 'tool_calls') + mock.DONE


def answer(text):
    return mock.event(dict(content=text), 'stop') + mock.DONE


class McpStdio(unittest.TestCase):
    def setUp(self):
        session.Session.setUp(self)
        self.script = self.root / 'fake_mcp.py'
        self.script.write_text(FAKE, encoding='utf-8')
        self.log_file = self.home / 'mcp.log'

    def cli(self, *args, text='', code=0, cwd=None):
        return session.Session.cli(self, *args, text=text, code=code, cwd=cwd)

    def config(self, mode='discover', timeout=2000, name='demo', script_mode=None):
        cfg = {
            'servers': [{
                'name': name,
                'mode': mode,
                'transport': 'stdio',
                'command': sys.executable,
                'args': [str(self.script), str(self.log_file), script_mode or mode],
            }],
            'timeout_ms': timeout,
        }
        path = self.root / 'mcp config.json'
        path.write_text(json.dumps(cfg), encoding='utf-8')
        return str(path)

    def log_text(self):
        return self.log_file.read_text(encoding='utf-8') if self.log_file.exists() else ''

    def mcp_cli(self, *args, code=0, data=b''):
        env = dict(os.environ, LOCALAPPDATA=str(self.home), HOME=str(self.home), RCC_LOG='trace')
        p = subprocess.run([str(mock.BIN), 'mcp', *args], env=env, cwd=self.root,
                           input=data, capture_output=True, timeout=10)
        self.assertEqual(p.returncode, code, p.stderr.decode(errors='replace'))
        return p.stdout.decode(), p.stderr.decode(errors='replace')

    def run_approved(self, args, token_reply=None):
        with subprocess.Popen([str(mock.BIN), *args], env=self.env, cwd=self.root,
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                              stderr=subprocess.PIPE) as proc:
            timer = threading.Timer(15, proc.kill)
            timer.start()
            try:
                log = b''
                token = None
                while line := proc.stderr.readline():
                    log += line
                    match = re.match(rb'^Confirm (\d{6}) ', line)
                    if match:
                        token = match[1]
                        proc.stdin.write((token_reply if token_reply is not None else token) + b'\n')
                        proc.stdin.flush()
                        break
                if token is not None:
                    mock.close_stdin(proc)
                out, err = proc.communicate(timeout=12)
                return proc.returncode, out.decode(errors='replace'), (log + err).decode(errors='replace'), token
            finally:
                timer.cancel()
                if proc.poll() is None:
                    proc.kill()

    def test_stdio_cli_list_schema_and_approved_call(self):
        cfg = self.config()
        out, _ = self.mcp_cli('--config', cfg, 'list')
        self.assertIn('demo.echo', out)
        self.assertIn('demo.big', out)
        out, _ = self.mcp_cli('--config', cfg, 'status')
        self.assertIn('stdio  2026-07-28  ready  tools=4', out)
        out, _ = self.mcp_cli('--config', cfg, 'schema', 'openai')
        schema = json.loads(out)
        self.assertEqual(schema[0]['function']['name'], 'mcp__demo__big')
        self.assertEqual(schema[0]['function']['parameters']['type'], 'object')

        code, out, err, token = self.run_approved(['mcp', '--config', cfg, 'call', 'demo.echo', 'hello stdio'])
        self.assertEqual(code, 0, err)
        self.assertIsNotNone(token, err)
        self.assertEqual(out.strip(), 'hello stdio')
        self.assertIn('MCP stdio demo.echo', err)
        self.assertIn('call:echo', self.log_text())

    @unittest.skipUnless(mock.WIN, 'console windows are a Windows behaviour')
    def test_stdio_child_never_opens_a_console_window(self):
        """A stdio server is a background child: it must not allocate its own console.

        With rcc started without a console every server process would otherwise flash a
        console window — once per list / call, because each request spawns its own child.
        """
        cfg = self.config()
        env = dict(os.environ, LOCALAPPDATA=str(self.home), HOME=str(self.home))
        with mock.ConsoleWatch() as watch:
            p = subprocess.run([str(mock.BIN), 'mcp', '--config', cfg, 'list'], env=env,
                               cwd=self.root, capture_output=True, timeout=20,
                               creationflags=mock.DETACHED_PROCESS)
        self.assertEqual(p.returncode, 0, p.stderr)
        self.assertIn(b'demo.echo', p.stdout)
        self.assertEqual(watch.appeared, [])

    def test_stdio_stderr_is_captured_and_bounded(self):
        cfg = self.config(script_mode='fail_stdio')
        out,err = self.mcp_cli('--config', cfg, 'status', code=3)
        self.assertEqual(out.strip(), '')
        self.assertIn('MCP stderr:', err)
        self.assertIn('server-head-marker', err)
        self.assertIn('server-tail-marker', err)
        self.assertIn('...', err)
        self.assertNotIn('x' * 600, err)
        cfg = self.config(script_mode='noisy')
        out,err = self.mcp_cli('--config', cfg, 'list')
        self.assertIn('demo.echo', out)
        self.assertNotIn('MCP stderr', err)
        self.assertNotIn('noisy warning', err)

    def test_stdio_initialize_mode_and_invalid_schema(self):
        cfg = self.config(mode='initialize')
        out, _ = self.mcp_cli('--config', cfg, 'status')
        self.assertIn('2025-11-25', out)
        cfg_bad = self.config(script_mode='bad_schema')
        self.mcp_cli('--config', cfg_bad, 'list', code=3)

    def test_stdio_oversized_response_is_refused(self):
        # A server can write any amount before the 16 KiB result budget applies. rcc stops
        # reading after 4 MiB and refuses the server instead of buffering the whole reply.
        cfg = self.config(timeout=20000, script_mode='flood')
        started = time.monotonic()
        out, _err = self.mcp_cli('--config', cfg, 'list', code=3)
        self.assertLess(time.monotonic() - started, 10)
        self.assertEqual(out.strip(), '')

    def test_agent_mcp_dynamic_schema_and_approval(self):
        cfg = self.config()
        self.server.responses = [
            (200, call_event('mcp__demo__echo', {'text': 'hello mcp'})),
            (200, answer('done')),
        ]
        code, out, err, token = self.run_approved(
            ['-p', 'use mcp', '--mcp-config', cfg])
        self.assertEqual(code, 0, err)
        self.assertIsNotNone(token, err)
        self.assertEqual(out, 'done\n')
        self.assertIn('MCP mcp__demo__echo', err)
        self.assertIn('call:echo', self.log_text())
        self.assertEqual(len(self.server.requests), 2)
        first = self.server.requests[0][2]
        names = [x['function']['name'] for x in first.get('tools', [])]
        self.assertEqual(
            set(names),
            {'Skill', 'mcp__demo__echo', 'mcp__demo__big', 'mcp__demo__slow', 'mcp__demo__fail'},
        )
        tool = [x for x in first['tools'] if x['function']['name'] == 'mcp__demo__echo'][0]
        self.assertEqual(tool['function']['parameters']['required'], ['text'])
        second = self.server.requests[1][2]
        results = [m['content'] for m in second['messages'] if m['role'] == 'tool']
        self.assertEqual(results, ['hello mcp'])

    def test_agent_mcp_rules_allow_skips_approval_and_deny_blocks(self):
        cfg = self.config()
        rules = self.root / 'rules.json'
        rules.write_text(json.dumps({'rules': [
            {'tool': 'Mcp', 'match': 'mcp__demo__echo', 'decision': 'allow'},
            {'tool': 'Mcp', 'match': 'mcp__demo__big', 'decision': 'deny'},
        ]}), encoding='utf-8')
        self.server.responses = [
            (200, call_event('mcp__demo__big', {})),
            (200, call_event('mcp__demo__echo', {'text': 'hello via rule'})),
            (200, answer('done')),
        ]
        proc = subprocess.run(
            [str(mock.BIN), '-p', 'use mcp', '--mcp-config', cfg, '--rules', str(rules)],
            env=self.env, cwd=self.root, input=b'', capture_output=True, timeout=15,
        )
        self.assertEqual(proc.returncode, 0, proc.stderr.decode(errors='replace'))
        err = proc.stderr.decode(errors='replace')
        self.assertNotIn('Confirm', err)
        self.assertEqual(proc.stdout.decode(errors='replace'), 'done\n')
        self.assertNotIn('call:big', self.log_text())
        self.assertIn('call:echo', self.log_text())
        results = [
            m['content'] for m in self.server.requests[-1][2]['messages']
            if m['role'] == 'tool'
        ]
        self.assertEqual(results, ['Tool denied', 'hello via rule'])

    def test_agent_mcp_rules_match_scalar_arguments(self):
        cfg = self.config()
        rules = self.root / 'rules.json'
        rules.write_text(json.dumps({'rules': [
            {'tool': 'Mcp', 'match': 'mcp__demo__*', 'decision': 'deny',
             'arguments': {'text': '*secret*'}},
            {'tool': 'Mcp', 'match': 'mcp__demo__echo', 'decision': 'allow',
             'arguments': {'text': 'hello*'}},
        ]}), encoding='utf-8')
        self.server.responses = [
            (200, call_event('mcp__demo__echo', {'text': 'secret plan'})),
            (200, call_event('mcp__demo__echo', {'text': 'hello via arguments'})),
            (200, call_event('mcp__demo__echo', {'text': 'needs approval'})),
            (200, answer('done')),
        ]
        code, out, err, token = self.run_approved(
            ['-p', 'use mcp', '--mcp-config', cfg, '--rules', str(rules)],
            token_reply=b'no')
        self.assertEqual(code, 0, err)
        self.assertIsNotNone(token, err)
        self.assertEqual(len(re.findall(r'Confirm \d{6} ', err)), 1, err)
        self.assertIn('needs approval', err)
        self.assertEqual(out, 'done\n')
        # Only the argument-allowed call reaches the server.
        self.assertEqual(self.log_text().count('call:echo'), 1)
        results = [
            m['content'] for m in self.server.requests[-1][2]['messages']
            if m['role'] == 'tool'
        ]
        self.assertEqual(results, ['Tool denied', 'hello via arguments', 'Declined'])

    def test_agent_mcp_declined_call_is_not_sent(self):
        cfg = self.config()
        self.server.responses = [
            (200, call_event('mcp__demo__echo', {'text': 'should-not-run'})),
            (200, answer('after decline')),
        ]
        code, out, err, token = self.run_approved(
            ['-p', 'use mcp', '--mcp-config', cfg], token_reply=b'no')
        self.assertEqual(code, 0, err)
        self.assertIsNotNone(token, err)
        self.assertIn('after decline', out)
        self.assertNotIn('call:echo', self.log_text())
        second = self.server.requests[1][2]
        results = [m['content'] for m in second['messages'] if m['role'] == 'tool']
        self.assertEqual(results, ['Declined'])

    def test_agent_mcp_result_budget_and_tool_error(self):
        cfg = self.config()
        self.server.responses = [
            (200, call_event('mcp__demo__big', {})),
            (200, call_event('mcp__demo__fail', {})),
            (200, answer('done')),
        ]
        # Two approvals in one process: answer the fresh six-digit code for each.
        with subprocess.Popen(
                [str(mock.BIN), '-p', 'use mcp', '--mcp-config', cfg],
                env=self.env, cwd=self.root, stdin=subprocess.PIPE,
                stdout=subprocess.PIPE, stderr=subprocess.PIPE) as proc:
            timer = threading.Timer(15, proc.kill)
            timer.start()
            try:
                log = b''
                confirms = 0
                while line := proc.stderr.readline():
                    log += line
                    match = re.match(rb'^Confirm (\d{6}) ', line)
                    if match:
                        confirms += 1
                        proc.stdin.write(match[1] + b'\n')
                        proc.stdin.flush()
                        if confirms == 2:
                            break
                mock.close_stdin(proc)
                out, err = proc.communicate(timeout=12)
            finally:
                timer.cancel()
                if proc.poll() is None:
                    proc.kill()
        self.assertEqual(proc.returncode, 0, (log + err).decode(errors='replace'))
        self.assertEqual(confirms, 2)
        self.assertEqual(out.decode(), 'done\n')
        last = self.server.requests[-1][2]
        results = [m['content'] for m in last['messages'] if m['role'] == 'tool']
        self.assertEqual(len(results), 2)
        self.assertLessEqual(len(results[0].encode('utf-8')), 16384)
        self.assertTrue(results[0].endswith('[mcp result truncated to 16 KiB]'))
        self.assertEqual(results[1], 'boom')

    def test_agent_mcp_timeout_delivers_cancel_notification(self):
        cfg = self.config(timeout=250, script_mode='noisy_slow')
        self.server.responses = [
            (200, call_event('mcp__demo__slow', {})),
            (200, answer('timeout handled')),
        ]
        code, out, err, token = self.run_approved(
            ['-p', 'use mcp', '--mcp-config', cfg])
        self.assertEqual(code, 0, err)
        self.assertIsNotNone(token, err)
        self.assertEqual(out, 'timeout handled\n')
        self.assertIn('MCP stderr:', err)
        self.assertIn('noisy warning', err)
        last = self.server.requests[-1][2]
        results = [m['content'] for m in last['messages'] if m['role'] == 'tool']
        self.assertEqual(results, ['MCP request timed out'])
        self.assertIn('call:slow', self.log_text())
        self.assertIn('cancel:', self.log_text())

    def test_agent_mcp_flag_validation_and_default_off(self):
        self.server.responses = [(200, answer('plain'))]
        out, _ = self.cli('-p', 'hi')
        self.assertEqual(out, 'plain\n')
        names = [x['function']['name'] for x in self.server.requests[-1][2].get('tools', [])]
        self.assertFalse(any(n.startswith('mcp__') for n in names))

        before = len(self.server.requests)
        self.cli('-p', 'hi', '--mcp-config', str(self.root / 'missing.json'), code=2)
        self.cli('-p', 'hi', '--mcp-config', self.config(), '--mcp-config', self.config(), code=2)
        self.cli('chat', '--mcp-config', str(self.root / 'missing.json'), text='hi\n', code=2)
        self.cli('chat', '--mcp-config', self.config(), '--mcp-config', self.config(), code=2)
        self.assertEqual(len(self.server.requests), before)

    def test_agent_mcp_invalid_schema_rejected(self):
        cfg = self.config(script_mode='bad_schema')
        self.cli('-p', 'hi', '--mcp-config', cfg, code=2)
        self.assertFalse(self.server.requests)


if __name__ == '__main__':
    unittest.main()