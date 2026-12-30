"""Offline MCP tests: these never load an external tool server or model."""
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile
import threading
import unittest
from network import BIN


def server(name='demo',mode='discover',**extra):
    return dict(name=name,mode=mode,transport='memory',**extra)


class MCP(unittest.TestCase):
    def setUp(self):
        tmp=tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root=Path(tmp.name)
        self.env=dict(os.environ,LOCALAPPDATA=tmp.name,HOME=tmp.name,RCC_LOG='trace',RCC_PROVIDER='openai')
        for key in ('OPENAI_API_KEY','ANTHROPIC_API_KEY'):
            self.env.pop(key,None)

    def config(self,*servers,timeout=2000):
        file=self.root/'test config.json'
        file.write_text(json.dumps(dict(servers=list(servers),timeout_ms=timeout)))
        return ['--config',str(file)]

    def cli(self,*args,code=0,data=b''):
        p=subprocess.run([BIN,'mcp',*args],env=self.env,cwd=self.root,input=data,capture_output=True,timeout=6)
        self.assertEqual(p.returncode,code,p.stderr)
        return p.stdout.decode(),p.stderr.decode()

    def test_default(self):
        out,err=self.cli()
        self.assertIn('2026-07-28  ready  tools=2',out)
        self.assertEqual(err.count('tools/list'),2)
        self.assertIn('server/discover',err)
        self.assertNotIn('initialize',err)

    def test_legacy(self):
        out,err=self.cli(*self.config(server(mode='initialize')),'status')
        self.assertIn('2025-11-25',out)
        self.assertIn('initialize',err)
        self.assertNotIn('server/discover',err)

    def test_two_servers_and_schemas(self):
        cfg=self.config(server('first'),server('second','initialize'))
        listing,_=self.cli(*cfg,'list')
        self.assertEqual([s.split()[0] for s in listing.splitlines()],['first.count','first.echo','second.count','second.echo'])
        a=json.loads(self.cli(*cfg,'schema','openai')[0])
        b=json.loads(self.cli(*cfg,'schema','anthropic')[0])
        self.assertEqual(len({x['name'] for x in b}),4)
        for left,right in zip(a,b):
            self.assertEqual(left['function']['name'],right['name'])
            self.assertEqual(left['function']['parameters'],right['input_schema'])
            self.assertEqual(right['input_schema']['required'],['text'])

    def test_invalid_config(self):
        for configs in [[],[server(),server()],[server('bad.name')],[server(mode='auto')],
                        [server(command='unused')],[server(url='https://example.invalid')],
                        [dict(server(),transport='stdio')],[server(str(n)) for n in range(9)]]:
            out,err=self.cli(*self.config(*configs),code=2)
            self.assertFalse(out)
            self.assertNotIn('mcp.memory.request',err)

    def test_invalid_call(self):
        for args in [('unknown.echo','a'),('demo.unknown','a'),('demo.echo',''),('demo.echo','x'*1025),('demo.echo','a\nb')]:
            out,err=self.cli('call',*args,code=2)
            self.assertNotIn('Confirm',err)
            self.assertNotIn('tools/call',err)
            self.assertFalse(out)

    def test_declined(self):
        for data in [b'',b'no\n']:
            out,err=self.cli('call','demo.echo','hello',code=2,data=data)
            self.assertIn('Confirm',err)
            self.assertNotIn('tools/call',err)
            self.assertFalse(out)

    def test_approved(self):
        for mode,name,expected in [('discover','echo','a 蓝🙂'),('initialize','count','4')]:
            args=[BIN,'mcp',*self.config(server(mode=mode)),'call','demo.'+name,'a 蓝🙂']
            with subprocess.Popen(args,cwd=self.root,env=self.env,stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE) as p:
                timer=threading.Timer(8,p.kill)
                timer.start()
                try:
                    preview=b''
                    for line in p.stderr:
                        preview+=line
                        match=re.match(rb'Confirm (\d{6}) ',line)
                        if match:
                            break
                    self.assertNotIn(b'tools/call',preview)
                    self.assertIn('a 蓝🙂'.encode(),preview)
                    out,err=p.communicate(match[1]+b'\n',timeout=5)
                    self.assertEqual(p.returncode,0,err)
                    self.assertEqual(out.decode().strip(),expected)
                    self.assertEqual(err.count(b'tools/call'),1)
                finally:
                    timer.cancel()
                    if p.poll() is None:
                        p.kill()

    def test_timeout(self):
        out,err=self.cli(*self.config(server(delay_ms=600),timeout=50),'list',code=5)
        self.assertIn('timed out',err)
        self.assertFalse(out)

    def test_repl_local(self):
        p=subprocess.run([BIN,'chat','--plain'],env=self.env,cwd=self.root,
                         input=b'/mcp list\n/mcp call demo.echo test\nno\n/exit\n',capture_output=True,timeout=6)
        self.assertEqual(p.returncode,2,p.stderr)
        self.assertIn(b'demo.echo',p.stdout)
        self.assertNotIn(b'tools/call',p.stderr)
        self.assertFalse((self.root/'.rcc').exists())


if __name__=='__main__':
    unittest.main()
