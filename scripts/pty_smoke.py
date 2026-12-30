"""Optional Windows ConPTY checks. Requires pywinpty. No real model traffic."""
from pathlib import Path
import os
import queue
import sys
import threading
import tempfile
import time
from winpty import PtyProcess

sys.path.insert(0,str(Path(__file__).resolve().parents[1]/'tests'))
import network as mock


class Live(mock.Handler):
    def do_POST(self):
        import json
        body=json.loads(self.rfile.read(int(self.headers['Content-Length'])))
        question=body['messages'][-1]['content']
        self.server.prompts.append(question)
        self.send_response(200)
        self.send_header('Content-Type','text/event-stream')
        self.end_headers()
        if question=='propose':
            call=dict(index=0,id='new',type='function',function=dict(name='Write',arguments=json.dumps(dict(file_path='draft.txt',content='sample'))))
            self.wfile.write(mock.event(dict(tool_calls=[call]),'tool_calls')+mock.DONE)
            return
        self.wfile.write(mock.event(dict(content='FIRST-DELTA'),None))
        self.wfile.flush()
        if question=='cancel':
            self.server.stop.wait(10)
            return
        if not self.server.release.wait(10):
            return
        self.wfile.write(mock.event(dict(content='-LAST-DELTA'),'stop')+mock.DONE)


def smoke():
    server=mock.ThreadingHTTPServer(('127.0.0.1',0),Live)
    server.release=threading.Event()
    server.stop=threading.Event()
    server.prompts=[]
    threading.Thread(target=server.serve_forever,daemon=True).start()
    env=dict(os.environ,RCC_PROVIDER='openai',OPENAI_API_KEY=mock.KEY,OPENAI_MODEL='pty-model',NO_COLOR='1',
             OPENAI_BASE_URL=f'http://127.0.0.1:{server.server_port}/v1',TERM='xterm-256color')
    tmp=tempfile.TemporaryDirectory()
    work=Path(tmp.name)/'work'
    work.mkdir()
    env.update(LOCALAPPDATA=tmp.name,HOME=tmp.name)
    p=PtyProcess.spawn([str(mock.BIN),'chat','--no-save','--root',str(work),'--allow-edit','draft.txt'],env=env,dimensions=(25,125))
    chunks=queue.Queue()
    def reader():
        try:
            while data:=p.read(4096):
                chunks.put(data)
        except (EOFError,OSError):
            pass
    threading.Thread(target=reader,daemon=True).start()
    seen=''
    def expect(marker):
        nonlocal seen
        deadline=time.monotonic()+8
        while time.monotonic()<deadline:
            if marker in seen:
                head,seen=seen.split(marker,1)
                return head
            try:
                seen+=chunks.get(timeout=0.2)
            except queue.Empty:
                continue
        raise AssertionError(ascii((marker,seen[-500:])))
    try:
        expect('pty-model')
        p.write('test\r')
        expect('FIRST-DELTA')
        server.release.set()
        expect('LAST-DELTA')
        assert 'FIRST-DELTA' not in expect('history 1/1')
        p.write('cancel\r')
        expect('FIRST-DELTA')
        p.write('\x1b')
        expect('Cancelled')
        expect('history 1/1')
        p.write('/us\t\r')
        expect('reported_tokens=')
        expect('history 1/1')
        p.write('\x1b[A\r')
        expect('history 2/2')
        p.write('\x1bOQ')
        expect('paste>')
        p.write('part1\rpart2\x1bOQ\r')
        expect('history 3/3')
        p.write('propose\r')
        expect('Esc cancels')
        p.write('\x1b')
        expect('Cancelled')
        expect('history 3/3')
        assert not (work/'draft.txt').exists()
        assert server.prompts==['test','cancel','test','part1\npart2','propose'],server.prompts
        p.write('/exit\r')
        deadline=time.monotonic()+5
        while p.isalive() and time.monotonic()<deadline:
            time.sleep(0.05)
        if p.isalive():
            raise AssertionError('ConPTY did not exit normally')
        print('ConPTY: streaming, ESC, completion, history, multiline paste and approval cancellation OK')
    finally:
        server.release.set()
        server.stop.set()
        server.shutdown()
        server.server_close()
        p.close(force=True)
        tmp.cleanup()


if __name__=='__main__':
    smoke()
