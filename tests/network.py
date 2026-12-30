"""M2 contract tests. Only synthetic content and a loopback HTTP server."""
import ctypes
import json
import os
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
BIN = Path(__file__).resolve().parents[1] / 'target/debug' / ('rcc.exe' if WIN else 'rcc')
KEY = 'test-only-sentinel'


def event(delta, reason):
    choice = dict(index=0, delta=delta, finish_reason=reason)
    return b'data: ' + json.dumps(dict(choices=[choice]), ensure_ascii=False).encode() + b'\r\n\r\n'


def read(name):
    call = dict(index=0, id='c1', type='function', function=dict(
        name='Read', arguments=json.dumps(dict(file_path=name))))
    return event(dict(tool_calls=[call]), 'tool_calls')


DONE = b'data: [DONE]\r\n\r\n'
ANSWER = event(dict(content='蓝色'), 'stop') + DONE


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers['Content-Length'])))
        self.server.requests.append((self.path, self.headers['Authorization'], body))
        status, data = self.server.responses.pop(0) if self.server.responses else (500, b'')
        self.send_response(status)
        self.send_header('Content-Type', 'text/event-stream')
        self.end_headers()
        self.server.ready.set()
        if data is None:
            self.server.release.wait(6)
        else:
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
        self.env = dict(os.environ, OPENAI_API_KEY=KEY, OPENAI_MODEL='mock',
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
        self.assertEqual(msgs[1]['tool_calls'][0]['id'], 'c1')
        self.assertEqual(msgs[2], dict(role='tool', tool_call_id='c1', content='蓝色'))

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

    def test_a08_cancel(self):
        self.server.responses = [(200, None)]
        if WIN and '--isolated' not in sys.argv:
            # Never deliver a console signal to the developer's terminal.
            child = subprocess.run([sys.executable, __file__, '--isolated'], capture_output=True,
                                   creationflags=subprocess.CREATE_NEW_CONSOLE, timeout=12)
            self.assertEqual(child.returncode, 0, child.stderr.decode(errors='replace'))
            return
        if WIN:
            # Clear an inherited ignore-Ctrl+C flag before spawning the test process.
            self.assertTrue(ctypes.windll.kernel32.SetConsoleCtrlHandler(None, False))
        with subprocess.Popen(self.command(), env=self.env, stdout=subprocess.PIPE, stderr=subprocess.PIPE) as p:
            try:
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
                self.assertEqual(len(self.server.requests), 1)
            finally:
                if p.poll() is None:
                    p.kill()


if __name__ == '__main__':
    unittest.main(argv=[sys.argv[0], 'Contracts.test_a08_cancel'] if '--isolated' in sys.argv else None)
