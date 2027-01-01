"""M2 contract tests. Only synthetic content and a loopback HTTP server."""
import ctypes
import json
import os
import re
from pathlib import Path
import signal
import subprocess
import sys
import tempfile
import threading
import time
import unittest
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

WIN = os.name == 'nt'
PROFILE = 'release' if os.environ.get('RCC_TEST_RELEASE') == '1' else 'debug'
BIN = Path(__file__).resolve().parents[1] / os.environ.get('CARGO_TARGET_DIR','target') / PROFILE / ('rcc.exe' if WIN else 'rcc')
KEY = 'test-only-sentinel'


def close_stdin(proc):
    """Close child stdin and detach it so communicate() does not flush a closed pipe (POSIX)."""
    proc.stdin.close()
    proc.stdin = None


def send_ctrl_c(p):
    """Ctrl+C to the whole console group (rcc and this test) without killing the test."""
    if WIN:
        ids = (ctypes.c_uint * 8)()
        count = ctypes.windll.kernel32.GetConsoleProcessList(ids, 8)
        assert {os.getpid(), p.pid} <= set(ids) - {0}, (count, ids[:count])
        signal.signal(signal.SIGINT, signal.SIG_IGN)
        assert ctypes.windll.kernel32.GenerateConsoleCtrlEvent(0, 0)
    else:
        p.send_signal(signal.SIGINT)


def event(delta, reason):
    choice = dict(index=0, delta=delta, finish_reason=reason)
    return b'data: ' + json.dumps(dict(choices=[choice]), ensure_ascii=False).encode() + b'\r\n\r\n'


def read(name):
    call = dict(index=0, id='c1', type='function', function=dict(
        name='Read', arguments=json.dumps(dict(file_path=name))))
    return event(dict(tool_calls=[call]), 'tool_calls')


DONE = b'data: [DONE]\r\n\r\n'
ANSWER = event(dict(content='蓝色'), 'stop') + DONE

CONSOLE_CLASSES = ('ConsoleWindowClass', 'CASCADIA_HOSTING_WINDOW_CLASS')
# A host that runs rcc without a console: Windows-only value, declared here so the tests
# that need it stay importable everywhere.
DETACHED_PROCESS = getattr(subprocess, 'DETACHED_PROCESS', 0x00000008)


def console_windows():
    """Visible console-hosted top-level windows as (hwnd, class). Windows only."""
    user32 = ctypes.WinDLL('user32')
    found = []

    @ctypes.WINFUNCTYPE(ctypes.c_bool, ctypes.c_void_p, ctypes.c_void_p)
    def collect(hwnd, _):
        name = ctypes.create_unicode_buffer(64)
        user32.GetClassNameW(hwnd, name, 64)
        if name.value in CONSOLE_CLASSES and user32.IsWindowVisible(hwnd):
            found.append((hwnd, name.value))
        return True

    user32.EnumWindows(collect, None)
    return found


class ConsoleWatch:
    """Console windows that become visible while the block runs, polled every 10 ms.

    A background child created without CREATE_NO_WINDOW allocates a console of its own
    whenever rcc has none, and Windows shows that console as a window for ~100 ms.
    """

    def __enter__(self):
        self.known = {hwnd for hwnd, _ in console_windows()}
        self.appeared = []
        self.running = threading.Event()
        self.running.set()
        self.thread = threading.Thread(target=self.watch, daemon=True)
        self.thread.start()
        return self

    def watch(self):
        while self.running.is_set():
            for hwnd, name in console_windows():
                if hwnd not in self.known:
                    self.known.add(hwnd)
                    self.appeared.append(name)
            time.sleep(0.01)

    def __exit__(self, *exc):
        self.running.clear()
        self.thread.join()
        return False


def run_isolated(script, test_name, timeout):
    """Run one test of `script` in a console of its own that has no window (Windows only).

    Ctrl+C reaches every process attached to the console, so the cancel tests must not share
    the developer's console. `CREATE_NEW_CONSOLE` gives them a private one, but Windows shows
    it: one black window per cancel test, on every run. A child created with
    CREATE_NO_WINDOW by a parent that has no console gets a private console and no window, so
    the test is started through a launcher that has no console itself. Its standard streams are
    passed on explicitly: a process given a new console takes the console's streams instead,
    and the traceback of a failing test would be lost.
    """
    launch = ('import subprocess, sys; '
              'sys.exit(subprocess.call(sys.argv[1:], stdin=sys.stdin, stdout=sys.stdout, '
              '                        stderr=sys.stderr, creationflags=subprocess.CREATE_NO_WINDOW))')
    return subprocess.run(
        [sys.executable, '-c', launch, sys.executable, str(script), '--isolated', test_name],
        capture_output=True, creationflags=DETACHED_PROCESS, timeout=timeout)


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers['Content-Length'])))
        self.server.requests.append((self.path, self.headers['Authorization'], body))
        if hasattr(self.server,'peers'):
            self.server.peers.append(self.client_address)
        if hasattr(self.server, 'auth'):
            self.server.auth.append((self.headers.get('x-api-key'), self.headers.get('anthropic-version')))
        status, data = self.server.responses.pop(0) if self.server.responses else (500, b'')
        self.send_response(status)
        if status == 307:
            self.send_header('Location', '/another')
        self.send_header('Content-Type', 'text/event-stream')
        if hasattr(self.server,'peers'):
            self.send_header('Content-Length',str(len(data)))
        self.end_headers()
        self.server.ready.set()
        if data is None:
            self.server.release.wait(6)
        else:
            if callable(data):
                data = data()
            self.wfile.write(data)


class Contracts(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        (self.root / 'a.txt').write_bytes('蓝色'.encode())
        self.server = s = ThreadingHTTPServer(('127.0.0.1', 0), Handler)
        s.responses, s.requests = [], []
        s.ready, s.release = threading.Event(), threading.Event()
        threading.Thread(target=s.serve_forever, args=(0.02,), daemon=True).start()
        self.addCleanup(s.server_close)
        self.addCleanup(s.shutdown)
        self.addCleanup(s.release.set)
        self.env = dict(os.environ, RCC_PROVIDER='openai', OPENAI_API_KEY=KEY, OPENAI_MODEL='mock',
                        OPENAI_BASE_URL=f'http://127.0.0.1:{s.server_port}/v1')

    def command(self, name='a.txt'):
        return [str(BIN), '-p', 'color?', '--root', str(self.root), '--allow-read', name]

    def invoke(self, name='a.txt'):
        p = subprocess.run(self.command(name), env=self.env, capture_output=True, timeout=6)
        self.assertNotIn(KEY.encode(), p.stderr + p.stdout)
        return p

    def test_a09_roundtrip(self):
        self.server.responses = [(200, read('a.txt') + DONE), (200, ANSWER)]
        p = self.invoke()
        self.assertEqual((p.returncode, p.stdout, p.stderr), (0, '蓝色\n'.encode(), b''))
        first, second = self.server.requests
        self.assertEqual(first[:2], ('/v1/chat/completions', 'Bearer ' + KEY))
        self.assertTrue(first[2]['stream'])
        self.assertNotIn('蓝色', str(first[2]))
        msgs = second[2]['messages']
        self.assertEqual(msgs[2]['tool_calls'][0]['id'], 'c1')
        self.assertEqual(msgs[3], dict(role='tool', tool_call_id='c1', content='蓝色'))

    def test_a06_a09_errors(self):
        for status, data, code in [(200, read('a.txt'), 3), (200, b'data: bad\n\n', 3),
                                   (401, KEY.encode(), 5), (200, b'data: [DONE]\n\n', 3)]:
            self.server.responses = [(status, data)]
            p = self.invoke()
            self.assertEqual((p.returncode, p.stdout), (code, b''))
        self.assertEqual(len(self.server.requests), 4)

    def test_a07_boundaries(self):
        (self.root / 'large').write_bytes(b'x' * 65537)
        (self.root / 'hidden').write_text('not shared')
        for name in ['large', '../a.txt', str(self.root / 'a.txt')]:
            self.assertEqual(self.invoke(name).returncode, 2)
        self.assertFalse(self.server.requests)
        self.server.responses = [(200, read('hidden') + DONE), (200, ANSWER)]
        self.assertEqual(self.invoke().returncode, 0)
        self.assertEqual(self.server.requests[1][2]['messages'][-1]['content'], 'Read denied')

    def test_a07_link(self):
        with tempfile.TemporaryDirectory() as other:
            (Path(other) / 'other.txt').write_text('private')
            link = self.root / 'link'
            if WIN:
                subprocess.run(['cmd', '/c', 'mklink', '/J', str(link), other], check=True, capture_output=True)
            else:
                link.symlink_to(other, target_is_directory=True)
            self.assertEqual(self.invoke('link/other.txt').returncode, 2)
            self.assertFalse(self.server.requests)

    def test_r11_help(self):
        for arg, expected in [('--help', b'--allow-read'), ('--version', b'rcc ' )]:
            env = self.env.copy()
            del env['OPENAI_API_KEY']
            p = subprocess.run([BIN, arg], env=env, capture_output=True, timeout=10, check=True)
            self.assertIn(expected, p.stdout)
        self.assertFalse(self.server.requests)

    def test_r12_configuration(self):
        for name, value in [('OPENAI_MODEL', ' '), ('OPENAI_API_KEY', ''),
                            ('OPENAI_BASE_URL', ''), ('OPENAI_BASE_URL', 'http://example.invalid'),
                            ('OPENAI_BASE_URL', self.env['OPENAI_BASE_URL'] + '?query')]:
            with self.subTest(name=name):
                p = subprocess.run(self.command(), env={**self.env, name: value}, timeout=10, capture_output=True)
                self.assertEqual(p.returncode, 2)
                self.assertNotIn(KEY.encode(), p.stderr)
        self.assertFalse(self.server.requests)

    def test_r13_redirect(self):
        self.server.responses = [(307, b''), (200, ANSWER)]
        self.assertEqual(self.invoke().returncode, 5)
        self.assertEqual(len(self.server.requests), 1)

    def test_r14_text_only(self):
        self.server.responses = [(200, ANSWER)]
        subprocess.run([BIN, '-p', 'color?'], env=self.env, capture_output=True, check=True, timeout=5)
        body = self.server.requests[0][2]
        self.assertEqual([t['function']['name'] for t in body.get('tools', [])], ['Skill'])

    def test_r15_bom(self):
        wire = b'\xef\xbb\xbf' + event(dict(content='蓝'), None) + b'data:\n\n' + event(dict(content='色'), 'stop') + DONE
        self.server.responses = [(200, wire)]
        self.assertEqual(self.invoke().stdout, '蓝色\n'.encode())

    def test_r16_invalid_tool_batches(self):
        call = dict(index=0, id='c', function=dict(name='Read', arguments='{"file_path":"a.txt"}'))
        for calls in [[call, dict(call, index=1)], [dict(call, index=1)],
                      [dict(call, function=dict(name='Write', arguments='{}'))],
                      [dict(call, function=dict(name='Read', arguments='{'))]]:
            self.server.responses = [(200, event(dict(tool_calls=calls), 'tool_calls') + DONE)]
            self.assertEqual(self.invoke().returncode, 3)
        self.server.responses = [(200, read('a.txt').replace(b'"finish_reason": "tool_calls"', b'"finish_reason": "stop"') + DONE)]
        self.assertEqual(self.invoke().returncode, 3)
        self.assertEqual(len(self.server.requests), 5)

    def test_r17_limits(self):
        self.server.responses = [(200, b':' + b'x' * (4 * 1024 * 1024))]
        self.assertEqual(self.invoke().returncode, 3)
        calls = [dict(index=i, id=str(i), function=dict(name='Read', arguments='{"file_path":"a.txt"}')) for i in range(17)]
        self.server.responses = [(200, event(dict(tool_calls=calls), 'tool_calls') + DONE)]
        self.assertEqual(self.invoke().returncode, 3)
        self.assertEqual(len(self.server.requests), 2)

    def test_r18_snapshot(self):
        other = self.root / 'other'
        for data in [b'\xff', b'abc\0def']:
            other.write_bytes(data)
            self.assertEqual(self.invoke('other').returncode, 2)
        original = 'x' * 65536
        other.write_bytes(original.encode())
        def change_file():
            other.write_text('changed')
            return read('other') + DONE
        self.server.responses = [(200, change_file), (200, ANSWER)]
        subprocess.run(self.command() + ['--allow-read', 'other'], env=self.env,
                       capture_output=True, check=True, timeout=6)
        first, second = self.server.requests
        schema = first[2]['tools'][0]['function']['parameters']['properties']['file_path']
        self.assertEqual(schema['enum'], ['a.txt', 'other'])
        self.assertTrue(second[2]['messages'][-1]['content'] == original)

    def test_r19_terminal(self):
        self.server.responses = [(200, event(dict(content='蓝\x1b[31m色\n\t尾\x07'), 'stop') + DONE)]
        self.assertEqual(self.invoke().stdout, '蓝[31m色\n\t尾\n'.encode())

    def test_r20_budget(self):
        self.server.responses = [(200, read('a.txt') + DONE)] * 9
        self.assertEqual(self.invoke().returncode, 4)
        self.assertEqual(len(self.server.requests), 8)

    def test_mixed_text_and_call(self):
        self.server.responses=[(200,event(dict(content='先读取'),None)+read('a.txt')+DONE),(200,ANSWER)]
        self.assertEqual(self.invoke().stdout,'蓝色\n'.encode())
        msgs=self.server.requests[1][2]['messages']
        self.assertEqual(msgs[2]['content'],'先读取')
        self.assertEqual(msgs[2]['tool_calls'][0]['id'],msgs[3]['tool_call_id'])

    def test_mixed_text_counts_toward_budget(self):
        self.env['RCC_CONTEXT_TOKENS']='1024'
        self.server.responses=[(200,event(dict(content='蓝'*1200),None)+read('a.txt')+DONE),(200,ANSWER)]
        self.assertEqual(self.invoke().returncode,4)
        self.assertEqual(len(self.server.requests),1)

    def test_refusal_prevents_tool_dispatch(self):
        self.server.responses=[(200,event(dict(refusal='declined'),None)+read('a.txt')+DONE)]
        self.assertEqual(self.invoke().returncode,3)
        self.assertEqual(len(self.server.requests),1)

    def test_whole_batch_rejected_on_bad_argument(self):
        valid=dict(index=0,id='good',function=dict(name='Read',arguments='{"file_path":"a.txt"}'))
        for name,args in [('Read',{'file_path':'bad\0name'}),('Grep',{'pattern':'蓝'*171}),
                          ('Edit',{'file_path':'','old_string':'x','new_string':'y'}),
                          ('Write',{'file_path':'new','content':'\0'})]:
            bad=dict(index=1,id='bad',function=dict(name=name,arguments=json.dumps(args)))
            self.server.responses=[(200,event(dict(tool_calls=[valid,bad]),'tool_calls')+DONE),(200,ANSWER)]
            p=subprocess.run(self.project_command()+['--trace-tools'],env=self.env,capture_output=True,timeout=6)
            self.assertEqual(p.returncode,3,(name,p.stderr))
            self.assertNotIn(b'tool.start',p.stderr)

    def project_command(self):
        return [BIN, '-p', 'summary', '--root', self.root, '--share-project']

    def test_r31_r35_project_tools(self):
        (self.root / 'sample.rs').write_bytes('fn main() {}\n'.encode())
        (self.root / '.env').write_text('private')
        specs = [('Glob', {'pattern':'**/*.rs'}), ('Grep', {'pattern':'fn main'}),
                 ('Read', {'file_path':'a.txt'}), ('Read', {'file_path':'.env'}),
                 ('Read', {'file_path':'../outside'})]
        calls = [dict(index=i, id=f'c{i}', type='function',
                      function=dict(name=name, arguments=json.dumps(args)))
                 for i, (name,args) in enumerate(specs)]
        self.server.responses = [(200, event(dict(tool_calls=calls), 'tool_calls') + DONE), (200, ANSWER)]
        p = subprocess.run(self.project_command() + ['--trace-tools'], env=self.env,
                           capture_output=True, timeout=6, check=True)
        self.assertEqual(p.stdout, '蓝色\n'.encode())
        self.assertEqual(p.stderr.count(b'tool.start'), 5)
        self.assertEqual(p.stderr.count(b'tool.end'), 5)
        for token in [b'.env', b'fn main', KEY.encode(), '蓝色'.encode()]:
            self.assertNotIn(token,p.stderr)
        first, second = self.server.requests
        self.assertEqual([x['function']['name'] for x in first[2]['tools']], ['Read','Glob','Grep','Skill'])
        self.assertNotIn('sample.rs', str(first))
        messages=second[2]['messages']
        self.assertEqual([x['tool_call_id'] for x in messages[3:]], [f'c{i}' for i in range(5)])
        self.assertEqual([x['content'] for x in messages[3:]],
                         ['sample.rs','sample.rs:1:fn main() {}','蓝色','Read denied','Read denied'])
        self.assertEqual([(x['function']['name'],json.loads(x['function']['arguments']))
                          for x in messages[2]['tool_calls']],specs)

    def test_r33_wrong_arguments(self):
        for args in [{'file_path':'a.txt'}, {'pattern':'a', 'unknown':1}, {'pattern':False},
                     {'pattern':'*','file_path':None}, ['*']]:
            call=dict(index=0,id='x',function=dict(name='Grep',arguments=json.dumps(args)))
            self.server.responses=[(200,event(dict(tool_calls=[call]),'tool_calls')+DONE)]
            p=subprocess.run(self.project_command(),env=self.env,capture_output=True,timeout=6)
            self.assertEqual(p.returncode,3)

    def test_r36_r37_permissions(self):
        for cmd in [self.command()+['--share-project'],[BIN,'-p','test','--share-project']]:
            p=subprocess.run(cmd,env=self.env,capture_output=True,timeout=5)
            self.assertEqual(p.returncode,2)
        self.assertFalse(self.server.requests)
        call=dict(index=0,id='x',function=dict(name='Glob',arguments='{"pattern":"*"}'))
        self.server.responses=[(200,event(dict(tool_calls=[call]),'tool_calls')+DONE),(200,ANSWER)]
        self.assertEqual(self.invoke().returncode,0)
        first, second=self.server.requests
        self.assertEqual([x['function']['name'] for x in first[2]['tools']],['Read','Skill'])
        self.assertEqual(second[2]['messages'][-1]['content'],'Tool denied')

    def test_r38_follow_up_read(self):
        call=dict(index=0,id='glob1',function=dict(name='Glob',arguments='{"pattern":"*.txt"}'))
        self.server.responses=[(200,event(dict(tool_calls=[call]),'tool_calls')+DONE),
                               (200,read('a.txt')+DONE),(200,ANSWER)]
        subprocess.run(self.project_command(),env=self.env,capture_output=True,check=True,timeout=6)
        first, second, third=self.server.requests
        self.assertEqual(second[2]['messages'][-1]['content'],'a.txt')
        self.assertEqual(third[2]['messages'][-1]['content'],'蓝色')

    def test_offline_doctor(self):
        for command in [[BIN,'doctor'],[BIN,'--no-save']]:
            p=subprocess.run(command,env=self.env,input=b'/doctor\n/exit\n',capture_output=True,check=True,timeout=5)
            self.assertIn(b'configuration=ok',p.stdout)
            self.assertNotIn(KEY.encode(),p.stdout+p.stderr)
            self.assertNotIn(self.env['OPENAI_BASE_URL'].encode(),p.stdout+p.stderr)
        self.assertFalse(self.server.requests)

    def test_invalid_doctor(self):
        for k,v in [('OPENAI_API_KEY',''),('OPENAI_MODEL',''),('RCC_INCLUDE_USAGE','false')]:
            p=subprocess.run([BIN,'doctor'],env={**self.env,k:v},capture_output=True,timeout=5)
            self.assertEqual(p.returncode,2)
            self.assertIn(k.encode(),p.stdout)
            self.assertNotIn(KEY.encode(),p.stdout+p.stderr)

    def test_no_usage_option(self):
        self.server.responses=[(200,ANSWER)]
        p=subprocess.run([BIN,'--no-save'],env={**self.env,'RCC_INCLUDE_USAGE':'0'},
                         input=b'hello\n/usage\n',capture_output=True,check=True,timeout=5)
        self.assertNotIn('stream_options',self.server.requests[0][2])
        self.assertIn(b'missing_requests=1',p.stdout)

    def test_http_diagnostic(self):
        for code in [400,401,403,422,429,503]:
            self.server.responses=[(code,b'private-response')]
            p=self.invoke()
            self.assertEqual(p.returncode,5)
            self.assertIn(f'HTTP {code}'.encode(),p.stderr)
            self.assertNotIn(b'private-response',p.stderr)
        self.assertEqual(len(self.server.requests),6)

    def test_markdown_pipe(self):
        answer='# Header\n```rust\nfn main() {}\n```'
        self.server.responses=[(200,event(dict(content=answer),'stop')+DONE)]
        p=subprocess.run([BIN,'--no-save'],env=self.env,input=b'hello\n',capture_output=True,timeout=5)
        self.assertEqual(p.stdout,(answer+'\n').encode())

    def test_plain_chat_fallback(self):
        self.server.responses=[(200,event(dict(content='一'),None)+event(dict(content='二'),'stop')+DONE)]
        p=subprocess.run([BIN,'chat','--plain','--no-save'],env=self.env,input=b'hello\n/exit\n',capture_output=True,timeout=6,check=True)
        self.assertEqual(p.stdout,'一二\n'.encode())
        self.assertNotIn(b'\x1b',p.stderr)

    def test_openai_limit_and_stream_error(self):
        for wire,code in [(event(dict(content='partial'),'length')+DONE,4),
                          (b'data: {"error":{"message":"sensitive-text"}}\n\n',5)]:
            self.server.responses=[(200,wire)]
            p=self.invoke()
            self.assertEqual(p.returncode,code)
            self.assertFalse(p.stdout)
            self.assertNotIn(b'sensitive-text',p.stderr)

    def test_http_connection_scope(self):
        class Persistent(Handler):
            protocol_version='HTTP/1.1'
        self.server.RequestHandlerClass=Persistent
        self.server.peers=[]
        self.server.responses=[(200,ANSWER)]*4
        p=subprocess.run([BIN,'--no-save'],input=b'a\nb\n/model openai:other\nc\nd\n',
                         capture_output=True,env=self.env,timeout=8,check=True)
        self.assertEqual(p.stdout.count('蓝色'.encode()),4)
        a,b,c,d=self.server.peers
        self.assertEqual(a,b)
        self.assertNotEqual(b,c)
        self.assertEqual(c,d)

    def test_diagnostic_levels(self):
        self.env['RCC_LOG']='trace'
        self.server.responses=[(200,read('a.txt')+DONE),(200,ANSWER)]
        p=self.invoke()
        self.assertIn(b'model.request round=2',p.stderr)
        self.assertIn(b'tool.end Read ok',p.stderr)
        for token in [b'a.txt',b'color?',KEY.encode(),'蓝色'.encode()]:
            self.assertNotIn(token,p.stderr)
        self.env['RCC_LOG']='quiet'
        self.server.responses=[(200,ANSWER)]
        self.assertFalse(self.invoke().stderr)
        self.env['RCC_LOG']='unsupported'
        self.assertEqual(self.invoke().returncode,2)

    def test_no_preview_in_pipe(self):
        self.server.responses=[(200,event(dict(content='unfinished'),None))]
        p=subprocess.run([BIN,'--no-save'],env=self.env,input=b'hello\n/exit\n',capture_output=True,timeout=6)
        self.assertEqual(p.returncode,3)
        self.assertEqual(p.stdout,b'')
        self.assertIn(b'not saved',p.stderr)

    def test_context_batch_preserves_ids(self):
        self.env['RCC_CONTEXT_TOKENS']='4096'
        (self.root/'a.txt').write_bytes(('中文'*10000).encode())
        calls=[dict(index=i,id=str(i),type='function',function=dict(name='Read',arguments='{"file_path":"a.txt"}')) for i in range(16)]
        self.server.responses=[(200,event(dict(tool_calls=calls),'tool_calls')+DONE),(200,ANSWER)]
        p=self.invoke()
        self.assertEqual(p.returncode,0,p.stderr)
        self.assertIn(b'shortened',p.stderr)
        msgs=self.server.requests[1][2]['messages']
        self.assertEqual([m['tool_call_id'] for m in msgs[3:]],[str(i) for i in range(16)])
        self.assertEqual(len(msgs[2]['tool_calls']),16)
        self.assertTrue(msgs[3]['content'].endswith('[tool output truncated]'))
        self.assertLess(sum(len(m['content']) for m in msgs[3:]),3584)

    def test_context_rejects_oversize(self):
        self.env['RCC_CONTEXT_TOKENS']='1024'
        p=subprocess.run([BIN,'-p','x'*4096],env=self.env,capture_output=True,timeout=6)
        self.assertEqual(p.returncode,4)
        self.assertIn(b'ContextFull',p.stderr)
        self.assertFalse(self.server.requests)
        self.env['RCC_CONTEXT_TOKENS']='-1'
        self.assertEqual(self.invoke().returncode,2)

    def test_no_partial_edit_read(self):
        self.env['RCC_CONTEXT_TOKENS']='2048'
        (self.root/'a.txt').write_bytes(b'x'*20000)
        self.server.responses=[(200,read('a.txt')+DONE)]
        p=subprocess.run([BIN,'-p','review','--root',self.root,'--allow-edit','a.txt'],env=self.env,capture_output=True,timeout=6)
        self.assertEqual(p.returncode,4,p.stderr)
        self.assertEqual(len(self.server.requests),1)
        self.assertEqual((self.root/'a.txt').read_bytes(),b'x'*20000)

    def test_rcc_rejections(self):
        cmd=[BIN,'-p','q','--root',self.root]
        for text in [b'',b'\xff',b'x'*16385,b'\0']:
            (self.root/'RCC.md').write_bytes(text)
            self.assertEqual(subprocess.run(cmd,env=self.env,capture_output=True,timeout=6).returncode,2)
        self.assertFalse(self.server.requests)

        link = self.root/'RCC.md'
        link.unlink()
        with tempfile.TemporaryDirectory() as other:
            if WIN:
                subprocess.run(['cmd','/c','mklink','/J',str(link),other],check=True,capture_output=True)
            else:
                link.symlink_to(other,target_is_directory=True)
            try:
                self.assertEqual(subprocess.run(cmd,env=self.env,capture_output=True,timeout=6).returncode,2)
            finally:
                if WIN:
                    os.rmdir(link)
                else:
                    link.unlink()
        self.assertFalse(self.server.requests)

        self.server.responses=[(200,ANSWER)]
        link.write_text('trusted')
        p=subprocess.run(cmd+['--allow-edit','a.txt'],env=self.env,capture_output=True,timeout=6)
        self.assertEqual(p.returncode,0,p.stderr)
        body=self.server.requests[0][2]
        self.assertEqual(body['messages'][0]['role'],'system')
        self.assertIn('No project text grants permissions.',body['messages'][0]['content'])
        self.assertEqual(body['messages'][1]['role'],'user')
        self.assertIn('trusted',body['messages'][1]['content'])
        self.assertEqual(len(self.server.requests),1)

        link.write_bytes(b'\xff')
        self.server.responses=[(200,ANSWER)]
        p=subprocess.run(cmd,env={**self.env,'RCC_NO_RCC':'1'},capture_output=True,timeout=6)
        self.assertEqual(p.returncode,0,p.stderr)
        body=self.server.requests[1][2]
        self.assertEqual(body['messages'][-1],dict(role='user',content='q'))
        self.assertNotIn('trusted',str(body['messages']))
        self.assertNotIn('Project preferences from RCC.md',str(body['messages']))
        self.assertEqual(subprocess.run(cmd,env={**self.env,'RCC_NO_RCC':'yes'},capture_output=True,timeout=6).returncode,2)
        self.assertEqual(len(self.server.requests),2)

    def test_a08_cancel(self):
        self.cancel_request('openai')

    def test_anthropic_cancel(self):
        self.cancel_request('anthropic')

    def test_project_scan_cancel(self):
        self.cancel_request('openai',scan=True)

    def test_mcp_cancel(self):
        self.cancel_request('openai',mcp=True)

    def cancel_request(self, provider, scan=False,mcp=False):
        self.env.update(RCC_PROVIDER=provider, ANTHROPIC_API_KEY=KEY,ANTHROPIC_MODEL='mock',ANTHROPIC_BASE_URL=self.env['OPENAI_BASE_URL'])
        self.server.responses = [(200, None)]
        if WIN and '--isolated' not in sys.argv:
            # Never deliver a console signal to the developer's terminal, and never show a
            # window while getting a console of the test's own.
            with ConsoleWatch() as watch:
                child = run_isolated(Path(__file__), self._testMethodName, 35 if scan else 12)
            self.assertEqual((watch.appeared, child.returncode), ([], 0),
                             child.stderr.decode(errors='replace'))
            return
        if WIN:
            # Clear an inherited ignore-Ctrl+C flag before spawning the test process.
            self.assertTrue(ctypes.windll.kernel32.SetConsoleCtrlHandler(None, False))
        if scan:
            self.env['RCC_LOG']='trace'
            for i in range(1024):
                (self.root/f'{i}.txt').touch()
        cmd=self.project_command() if scan else self.command()
        if mcp:
            cfg=self.root/'mcp.json'
            cfg.write_text(json.dumps(dict(timeout_ms=10000,servers=[dict(name='slow',transport='memory',mode='discover',delay_ms=5000)])))
            self.env['RCC_LOG']='trace'
            cmd=[BIN,'mcp','--config',cfg,'list']
        with subprocess.Popen(cmd, env=self.env, stdout=subprocess.PIPE, stderr=subprocess.PIPE) as p:
            try:
                if mcp:
                    self.assertEqual(p.stderr.readline().strip(),b'mcp.memory.request server/discover')
                elif scan:
                    self.assertEqual(p.stderr.readline().strip(),b'snapshot.start')
                else:
                    self.assertTrue(self.server.ready.wait(4), 'waiting for request')
                start = time.monotonic()
                if WIN:
                    ids = (ctypes.c_uint * 8)()
                    self.assertEqual(ctypes.windll.kernel32.GetConsoleProcessList(ids, 8), 2)
                    self.assertEqual(set(ids) - {0}, {os.getpid(), p.pid})
                    signal.signal(signal.SIGINT, signal.SIG_IGN)
                    self.assertTrue(ctypes.windll.kernel32.GenerateConsoleCtrlEvent(0, 0))
                else:
                    p.send_signal(signal.SIGINT)
                out, err = p.communicate(timeout=2)
                self.assertLess(time.monotonic()-start, 2)
                self.assertEqual((p.returncode, out), (130, b''), err)
                self.assertEqual(len(self.server.requests), 0 if scan or mcp else 1)
            finally:
                if p.poll() is None:
                    p.kill()

    def isolated_cancel(self):
        """Windows: rerun this test in a private windowless console; True when delegated."""
        if WIN and '--isolated' not in sys.argv:
            with ConsoleWatch() as watch:
                child = run_isolated(Path(__file__), self._testMethodName, 20)
            self.assertEqual((watch.appeared, child.returncode), ([], 0),
                             child.stderr.decode(errors='replace'))
            return True
        if WIN:
            # Clear an inherited ignore-Ctrl+C flag before spawning the test process.
            self.assertTrue(ctypes.windll.kernel32.SetConsoleCtrlHandler(None, False))
        return False

    def confirm_token(self, p):
        log = b''
        while line := p.stderr.readline():
            log += line
            token = re.match(rb'^Confirm (\d{6}) ', line)
            if token:
                return token.group(1)
        self.fail(log.decode(errors='replace'))

    def isolated_home(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        return Path(tmp.name)

    def edit_rounds(self):
        (self.root / 'a.txt').write_text('one\n')
        edit = dict(index=0, id='c2', type='function', function=dict(
            name='Edit', arguments=json.dumps(dict(
                file_path='a.txt', old_string='one', new_string='two'))))
        self.server.responses = [(200, read('a.txt') + DONE),
                                 (200, event(dict(tool_calls=[edit]), 'tool_calls') + DONE),
                                 (200, None)]

    def test_edit_commit_not_preemptible(self):
        if self.isolated_cancel():
            return
        home = self.isolated_home()
        self.edit_rounds()
        cmd = [str(BIN), '-p', 'color?', '--root', str(self.root), '--allow-edit', 'a.txt']
        with subprocess.Popen(cmd, env=dict(self.env, LOCALAPPDATA=str(home), HOME=str(home)),
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE) as p:
            try:
                token = self.confirm_token(p)
                p.stdin.write(token + b'\n')
                p.stdin.flush()
                send_ctrl_c(p)
                out, err = p.communicate(timeout=4)
            finally:
                if p.poll() is None:
                    p.kill()
        err = err.decode(errors='replace')
        self.assertEqual((p.returncode, out), (130, b''), err)
        self.assertIn('Partial completion', err)
        self.assertIn('Checkpoint: rcc-', err)
        self.assertEqual((self.root / 'a.txt').read_text(), 'two\n')
        checkpoints = list((home / '.rcc' / 'checkpoints').iterdir())
        self.assertEqual(len(checkpoints), 1)
        self.assertTrue(checkpoints[0].name.startswith('rcc-'))
        self.assertEqual(len(self.server.requests), 2)

    def test_nontty_approval_cancel(self):
        if self.isolated_cancel():
            return
        home = self.isolated_home()
        self.edit_rounds()
        cmd = [str(BIN), '-p', 'color?', '--root', str(self.root), '--allow-edit', 'a.txt']
        with subprocess.Popen(cmd, env=dict(self.env, LOCALAPPDATA=str(home), HOME=str(home)),
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE) as p:
            try:
                self.confirm_token(p)
                send_ctrl_c(p)
                time.sleep(0.2)
                close_stdin(p)
                out, err = p.communicate(timeout=4)
            finally:
                if p.poll() is None:
                    p.kill()
        self.assertEqual((p.returncode, out), (130, b''), err.decode(errors='replace'))
        self.assertEqual((self.root / 'a.txt').read_text(), 'one\n')
        store = home / '.rcc' / 'checkpoints'
        self.assertEqual(list(store.iterdir()) if store.exists() else [], [])
        self.assertEqual(len(self.server.requests), 2)

    def test_readonly_exec_cancel(self):
        if self.isolated_cancel():
            return
        calls = [dict(index=i, id=f'm{i}', type='function', function=dict(
            name='Read', arguments=json.dumps(dict(file_path='a.txt')))) for i in range(8)]
        self.server.responses = [(200, event(dict(tool_calls=calls), 'tool_calls') + DONE),
                                 (200, None)]
        with subprocess.Popen(self.command(), env=dict(self.env, RCC_LOG='trace'),
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE) as p:
            try:
                saw = False
                while line := p.stderr.readline():
                    if b'tool.start Read' in line:
                        saw = True
                        break
                self.assertTrue(saw)
                send_ctrl_c(p)
                out, err = p.communicate(timeout=4)
            finally:
                if p.poll() is None:
                    p.kill()
        self.assertEqual((p.returncode, out), (130, b''), err.decode(errors='replace'))
        self.assertEqual(len(self.server.requests), 1)


if __name__ == '__main__':
    unittest.main(argv=[sys.argv[0], 'Contracts.'+sys.argv[-1]] if '--isolated' in sys.argv else None)
