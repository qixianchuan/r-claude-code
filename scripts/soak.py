"""Bounded single-process chat exercise with local SSE, synthetic inputs and psutil."""
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import subprocess
import tempfile
import threading
import time

import psutil
import sys

# A host without a console would give every process started below a window of its own.
sys.path.insert(0, str(Path(__file__).resolve().parent))
import windowless
windowless.restart_hidden_console()

ROOT = Path(__file__).resolve().parents[1]
BIN = ROOT / os.environ.get('CARGO_TARGET_DIR', 'target') / 'release' / ('rcc.exe' if os.name == 'nt' else 'rcc')
ROUNDS = 1000


class Model(BaseHTTPRequestHandler):
    protocol_version = 'HTTP/1.1'

    def log_message(self, *args):
        pass

    def do_POST(self):
        payload = json.loads(self.rfile.read(int(self.headers['Content-Length'])))
        n = self.server.requests
        if payload['messages'][-1]['content'] != f'question-{n}' or len(payload['messages']) > 61:
            self.send_error(400)
            return
        self.server.requests += 1
        self.server.peers.add(self.client_address)
        data = b'data: {"choices":[{"index":0,"delta":{"content":"ok"},"finish_reason":"stop"}]}\n\ndata: [DONE]\n\n'
        self.send_response(200)
        self.send_header('Content-Length',str(len(data)))
        self.send_header('Content-Type','text/event-stream')
        self.end_headers()
        self.wfile.write(data)


def run(tmp, server):
    env = dict(os.environ, HOME=tmp, LOCALAPPDATA=tmp, RCC_PROVIDER='openai', OPENAI_MODEL='soak',
               OPENAI_API_KEY='synthetic', RCC_LOG='quiet', RCC_CONTEXT_TOKENS='4096',
               OPENAI_BASE_URL=f'http://127.0.0.1:{server.server_port}/v1')
    start = time.monotonic()
    with subprocess.Popen([BIN,'chat','--no-save','--history-budget','256'],cwd=tmp,env=env,
                          stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.DEVNULL) as proc:
        timer=threading.Timer(180,proc.kill)
        timer.start()
        try:
            child=psutil.Process(proc.pid)
            for n in range(ROUNDS):
                proc.stdin.write(f'question-{n}\n'.encode())
                proc.stdin.flush()
                if proc.stdout.readline().strip()!=b'ok':
                    raise RuntimeError(f'wrong output at {n}')
                if n+1 in [10,100,250,500,750,ROUNDS]:
                    handles=child.num_handles() if os.name=='nt' else child.num_fds()
                    print(n+1,round(child.memory_info().rss/1048576,2),handles,child.num_threads())
            proc.communicate(b'/exit\n',timeout=5)
            if proc.returncode or server.requests!=ROUNDS or (Path(tmp)/'.rcc').exists():
                raise RuntimeError('unexpected exit, request count or persisted files')
            print(f'{server.requests} requests, {len(server.peers)} connections, {time.monotonic()-start:.2f}s')
        finally:
            timer.cancel()
            if proc.poll() is None:
                proc.kill()


if __name__=='__main__':
    with tempfile.TemporaryDirectory() as tmp, ThreadingHTTPServer(('127.0.0.1',0),Model) as server:
        server.requests=0
        server.peers=set()
        threading.Thread(target=server.serve_forever,daemon=True).start()
        try:
            run(tmp,server)
        finally:
            server.shutdown()
