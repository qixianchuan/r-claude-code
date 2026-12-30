"""Cross-process chat contracts. Isolated HOME and synthetic loopback responses."""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import threading
import unittest

import network as mock


class Session(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.home = Path(tmp.name)
        self.root = self.home / 'work'
        self.root.mkdir()
        self.folder = self.home / '.rcc' / 'sessions'
        s = self.server = mock.ThreadingHTTPServer(('127.0.0.1', 0), mock.Handler)
        s.ready = threading.Event()
        s.requests, s.responses = [], [(200, mock.ANSWER)] * 8
        threading.Thread(target=s.serve_forever, args=(0.02,), daemon=True).start()
        self.addCleanup(s.server_close)
        self.addCleanup(s.shutdown)
        self.env = dict(os.environ, LOCALAPPDATA=str(self.home), HOME=str(self.home),
                        OPENAI_MODEL='mock', OPENAI_API_KEY=mock.KEY,
                        OPENAI_BASE_URL=f'http://127.0.0.1:{s.server_port}/v1')

    def cli(self, *args, text='', code=0, cwd=None):
        p = subprocess.run([mock.BIN, *args], env=self.env, cwd=cwd or self.root,
                           input=text.encode(), capture_output=True, timeout=8)
        self.assertEqual(p.returncode, code, p.stderr)
        return p.stdout.decode(), p.stderr.decode()

    def log(self):
        path, = self.folder.glob('*.jsonl')
        return path

    def messages(self):
        return [x['content'] for x in self.server.requests[-1][2]['messages']]

    def test_resume_and_list(self):
        out,_ = self.cli(text='第一问\n第二问\n/exit\n')
        self.assertEqual(out, '蓝色\n蓝色\n')
        self.assertEqual(self.messages(), ['第一问','蓝色','第二问'])
        path = self.log()
        self.assertIn(f'{path.stem}\t2\t第一问',self.cli('sessions')[0])
        self.cli('--resume',text='第三问\n')
        self.assertEqual(self.messages(), ['第一问','蓝色','第二问','蓝色','第三问'])
        self.cli('--resume',path.stem,text='第四问\n')
        self.assertEqual(len(self.log().read_bytes().splitlines()),5)

    def test_current_list_and_clear(self):
        out,_ = self.cli(text='first\n/sessions\n/clear\nsecond\n')
        self.assertIn('\t1\tfirst',out)
        self.assertEqual(self.messages(), ['second'])
        self.assertEqual(len(list(self.folder.glob('*.jsonl'))),2)

    def test_memory_and_multiline(self):
        out,_ = self.cli('--no-save',text='first\\\nsecond\n/history\n/help\n/exit\nignored\n')
        self.assertIn('1: first\nsecond',out)
        self.assertEqual(self.messages(),['first\nsecond'])
        self.cli('-p','temporary')
        self.assertFalse(self.folder.exists())

    def test_tail_and_bad_middle(self):
        self.cli(text='one\n')
        path=self.log()
        path.write_bytes(path.read_bytes()+b'{"question":')
        _,err=self.cli('--resume',path.stem,text='two\n')
        self.assertIn('incomplete',err)
        self.assertEqual(self.messages(),['one','蓝色','two'])
        lines=path.read_bytes().splitlines(keepends=True)
        path.write_bytes(lines[0]+b'bad\n'+lines[1])
        self.cli('--resume',path.stem,code=2)

    def test_no_tool_replay(self):
        (self.root/'a.txt').write_text('private-data')
        self.server.responses.insert(0,(200,mock.read('a.txt')+mock.DONE))
        self.cli('chat','--root','.','--allow-edit','a.txt',text='inspect\n')
        raw=self.log().read_text(encoding='utf-8')
        for value in ['private-data','--allow-edit',mock.KEY,'a.txt']:
            self.assertNotIn(value,raw)
        self.cli('--resume',text='followup\n')
        self.assertEqual(self.messages(),['inspect','蓝色','followup'])
        self.assertNotIn('tools',self.server.requests[-1][2])

    def test_scope(self):
        self.cli(text='private\n')
        name=self.log().stem
        self.cli('--resume',name,code=2,cwd=self.home)
        self.cli('--resume','../bad',code=2)
        self.env['OPENAI_MODEL']='different'
        self.cli('--resume',name,text='hello\n',code=2)
        self.assertEqual(len(self.server.requests),1)

    def test_history_budget(self):
        self.cli('chat','--history-budget','11',text='one\ntwo\nend\n')
        self.assertEqual(self.messages(),['two','蓝色','end'])
        self.assertEqual(len(self.log().read_bytes().splitlines()),4)

    def test_usage(self):
        frame=b'data: {"choices":[],"usage":{"total_tokens":42}}\n\n'
        self.server.responses[0]=(200,mock.event(dict(content='ok'),'stop')+frame+mock.DONE)
        self.cli(text='first\nsecond\n')
        out,_=self.cli('--resume',text='/usage\n')
        self.assertIn('reported_tokens=42 missing_requests=1',out)

    def test_failure_not_saved(self):
        self.server.responses.insert(0,(500,b''))
        self.cli(text='failed\nretry\n')
        self.assertEqual(self.messages(),['retry'])
        self.assertNotIn('failed',self.log().read_text(encoding='utf-8'))

    def test_switch(self):
        self.cli(text='old\n')
        sid=self.log().stem
        self.cli(text=f'other\n/resume {sid}\ncontinue\n')
        self.assertEqual(self.messages(),['old','蓝色','continue'])

    def test_concurrent_writer(self):
        self.cli(text='original\n')
        sid=self.log().stem
        with subprocess.Popen([mock.BIN,'--resume',sid],env=self.env,cwd=self.root,
                              stdin=subprocess.PIPE,stderr=subprocess.PIPE) as p:
            timer=threading.Timer(8,p.kill)
            timer.start()
            try:
                self.assertIn(b'Resumed:',p.stderr.readline()+p.stderr.readline())
                self.assertIn('busy',self.cli('--resume',sid,code=2)[1])
                self.assertIn(sid,self.cli('sessions')[0])
            finally:
                timer.cancel()
                p.communicate(b'/exit\n',timeout=3)
        self.cli('--resume',sid,text='next\n')
        self.assertEqual(self.messages(),['original','蓝色','next'])


if __name__=='__main__':
    unittest.main()
