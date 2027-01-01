"""Exercise edit/restore against a temporary workspace and isolated checkpoint store."""
import json
import os
from pathlib import Path
import re
import stat
import subprocess
import sys
import tempfile
import threading
import unittest

import network as mock


def frame(name, args, index=0):
    return dict(index=index, id=f'm{index}', type='function',
                function=dict(name=name, arguments=json.dumps(args)))


def tools(*calls):
    return mock.event(dict(tool_calls=list(calls)), 'tool_calls') + mock.DONE


class Edit(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.home = Path(temp.name)
        self.root = self.home / 'work'
        self.root.mkdir()
        self.env = dict(os.environ, LOCALAPPDATA=str(self.home), HOME=str(self.home))
        self.file = self.root / 'a.txt'
        self.original = '\ufeffone\r\n中文\r\n'.encode()
        self.file.write_bytes(self.original)
        self.edit = ['edit', 'a.txt', '--root', self.root, 'one', 'two']

    def invoke(self, args, code=0, approve=False, change=None):
        with subprocess.Popen([mock.BIN, *args], env=self.env, stdin=subprocess.PIPE,
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE) as proc:
            timer = threading.Timer(10, proc.kill)
            timer.start()
            try:
                log = b''
                if approve:
                    while line := proc.stderr.readline():
                        log += line
                        token = re.match(rb'^Confirm (\d{6}) ', line)
                        if token:
                            if change:
                                change()
                            proc.stdin.write(token[1] + b'\n')
                            proc.stdin.flush()
                            break
                    self.assertIsNotNone(re.search(rb'^Confirm \d{6} ',log,re.M), log)
                out, err = proc.communicate(timeout=8)
                log += err
                self.assertEqual(proc.returncode, code, (log,out))
                return log.decode(),out
            finally:
                timer.cancel()
                if proc.poll() is None:
                    proc.kill()

    def apply(self, args):
        log,_ = self.invoke(args+['--apply'], approve=True)
        return re.search(r'Checkpoint: (\S+)',log)[1]

    def test_preview_and_eof(self):
        log,_ = self.invoke(self.edit)
        self.assertIn('@@', log)
        self.assertIn('+\ufefftwo', log)
        self.assertNotIn('Confirm',log)
        log,_ = self.invoke(self.edit+['--apply'], 2)
        self.assertIn('Declined',log)
        self.assertEqual(self.file.read_bytes(),self.original)
        self.assertFalse((self.home/'.rcc').exists())

    def test_restart_restore(self):
        checkpoint = self.apply(self.edit)
        self.assertEqual(self.file.read_bytes(),self.original.replace(b'one',b'two'))
        restore = ['restore','a.txt','--root',self.root,checkpoint]
        self.invoke(restore)
        self.assertIn(b'two',self.file.read_bytes())
        self.invoke(restore+['--apply'],approve=True)
        self.assertEqual(self.file.read_bytes(),self.original)
        self.assertEqual(list(self.root.iterdir()),[self.file])

    def test_damaged_checkpoint_cannot_turn_edit_into_delete(self):
        checkpoint=self.apply(self.edit)
        path=self.home/'.rcc/checkpoints'/checkpoint
        saved=json.loads(path.read_bytes())
        original=self.file.read_bytes()
        for bad in [{k:v for k,v in saved.items() if k!='before'},dict(saved,before=None),
                    dict(saved,before='a\0b'),dict(saved,before='x'*65537),dict(saved,unknown=True)]:
            with self.subTest(keys=list(bad)):
                path.write_bytes(json.dumps(bad).encode())
                log,_=self.invoke(['restore','a.txt','--root',self.root,checkpoint],2)
                self.assertNotIn('DELETE',log)
                self.assertEqual(self.file.read_bytes(),original)

    def test_legacy_checkpoints_require_explicit_before(self):
        checkpoint=self.apply(self.edit)
        path=self.home/'.rcc/checkpoints'/checkpoint
        saved=json.loads(path.read_bytes())
        legacy={k:saved[k] for k in ('target','before','after')}
        path.write_bytes(json.dumps(legacy).encode())
        self.invoke(['restore','a.txt','--root',self.root,checkpoint,'--apply'],approve=True)
        self.assertEqual(self.file.read_bytes(),self.original)

    def test_concurrent_rcc_commit_lock(self):
        # A lock owned by another RCC instance must reject the commit before staging.
        lock=self.home/'.rcc/commit.lock'
        lock.parent.mkdir()
        with lock.open('w+b') as stream:
            stream.write(b'0')
            stream.seek(0)
            if mock.WIN:
                import msvcrt
                msvcrt.locking(stream.fileno(),msvcrt.LK_NBLCK,1)
            else:
                import fcntl
                fcntl.flock(stream,fcntl.LOCK_EX|fcntl.LOCK_NB)
            log,_=self.invoke(self.edit+['--apply'],2,approve=True)
            self.assertIn('busy',log)
            self.assertEqual(self.file.read_bytes(),self.original)
        self.apply(self.edit)

    def test_commit_lock_released_after_forced_termination(self):
        lock=self.home/'.rcc/commit.lock'
        lock.parent.mkdir()
        code=("import sys,time\n"
              "f=open(sys.argv[1],'w+b'); f.write(b'0'); f.flush(); f.seek(0)\n"
              "if sys.platform=='win32':\n"
              " import msvcrt; msvcrt.locking(f.fileno(),msvcrt.LK_NBLCK,1)\n"
              "else:\n"
              " import fcntl; fcntl.flock(f,fcntl.LOCK_EX|fcntl.LOCK_NB)\n"
              "print('locked',flush=True); time.sleep(60)\n")
        proc=subprocess.Popen([sys.executable,'-c',code,str(lock)],stdout=subprocess.PIPE,
                              stderr=subprocess.PIPE,text=True)
        try:
            self.assertEqual(proc.stdout.readline().strip(),'locked')
            log,_=self.invoke(self.edit+['--apply'],2,approve=True)
            self.assertIn('busy',log)
            self.assertEqual(self.file.read_bytes(),self.original)
            proc.kill()
            proc.wait(timeout=8)
        finally:
            if proc.poll() is None:
                proc.kill()
                proc.wait(timeout=8)
            proc.stdout.close()
            proc.stderr.close()
        self.apply(self.edit)
        self.assertEqual(self.file.read_bytes(),self.original.replace(b'one',b'two'))

    def test_readonly_target_is_rejected_without_checkpoint(self):
        os.chmod(self.file,stat.S_IREAD)
        try:
            log,_=self.invoke(self.edit+['--apply'],2,approve=True)
        finally:
            os.chmod(self.file,stat.S_IREAD|stat.S_IWRITE)
        self.assertIn('Read-only file',log)
        self.assertEqual(self.file.read_bytes(),self.original)
        self.assertFalse((self.home/'.rcc/checkpoints').exists())

    def test_stale_staging_is_cleaned_without_touching_checkpoints(self):
        checkpoint=self.apply(self.edit)
        self.invoke(['restore','a.txt','--root',self.root,checkpoint,'--apply'],approve=True)
        self.assertEqual(self.file.read_bytes(),self.original)
        store=self.home/'.rcc/checkpoints'
        stale=store/'.rcc-stage-stale'
        stale.write_bytes(b'partial')
        log,_=self.invoke(['restore','a.txt','--root',self.root,stale.name],2)
        self.assertIn('Checkpoint unavailable',log)
        second=self.apply(self.edit)
        self.assertNotEqual(second,checkpoint)
        self.assertFalse(stale.exists())
        self.assertEqual(sorted(p.name for p in store.iterdir()),sorted([checkpoint,second]))
        self.assertEqual(self.file.read_bytes(),self.original.replace(b'one',b'two'))

    def test_stale_approval(self):
        log,_=self.invoke(self.edit+['--apply'],2,True,lambda:self.file.write_bytes(b'external'))
        self.assertIn('changed',log)
        self.assertEqual(self.file.read_bytes(),b'external')

    def test_create_and_undo(self):
        args=['write','new.txt','--root',self.root,'新文件']
        checkpoint=self.apply(args)
        path=self.root/'new.txt'
        self.assertEqual(path.read_bytes(),'新文件'.encode())
        self.invoke(args,2)
        self.invoke(['restore','new.txt','--root',self.root,checkpoint,'--apply'],approve=True)
        self.assertFalse(path.exists())

    def test_restore_conflict_and_identity(self):
        checkpoint=self.apply(self.edit)
        self.file.write_bytes(b'changed again')
        for name,identifier in [('a.txt',checkpoint),('b.txt',checkpoint),('a.txt','../x')]:
            self.invoke(['restore',name,'--root',self.root,identifier,'--apply'],2)
        self.assertEqual(self.file.read_bytes(),b'changed again')

    def test_literal_and_overlap(self):
        self.file.write_bytes(b'aaa aa')
        args=self.edit[:4]+['aa',r'$1\z']
        self.invoke(args,2)
        self.file.write_bytes(b'aaa')
        self.invoke(args,2)
        self.apply(args+['--all'])
        self.assertEqual(self.file.read_bytes(),rb'$1\za')

    def test_binary_mixed_oversize(self):
        for data in [b'one\x00', b'one\r\nline\n', b'one\xff', b'one'*22000]:
            self.file.write_bytes(data)
            self.invoke(self.edit,2)
            self.assertEqual(self.file.read_bytes(),data)

    def test_path_boundary(self):
        for name in ['../out','.git/config','a.txt:stream','missing/x',str(self.home/'out')]:
            self.invoke(['write',name,'--root',self.root,'x'],2)
        self.assertFalse((self.home/'out').exists())

    def server(self, *responses):
        s=mock.ThreadingHTTPServer(('127.0.0.1',0),mock.Handler)
        s.ready=threading.Event()
        s.responses=[(200,data) for data in responses+(mock.ANSWER,)]
        s.requests=[]
        self.addCleanup(s.server_close)
        self.addCleanup(s.shutdown)
        threading.Thread(target=s.serve_forever,args=(0.02,),daemon=True).start()
        self.env.update(RCC_PROVIDER='openai',OPENAI_API_KEY=mock.KEY,OPENAI_MODEL='mock',
                        OPENAI_BASE_URL=f'http://127.0.0.1:{s.server_port}/v1')
        return s.requests

    def online(self,name='a.txt'):
        return ['-p','modify','--root',self.root,'--allow-edit',name]

    def test_decline_and_no_checkpoint(self):
        p=subprocess.run([mock.BIN,*self.edit,'--apply'],input=b'no\n',env=self.env,capture_output=True,timeout=6)
        self.assertEqual(p.returncode,2)
        self.assertIn(b'Declined',p.stderr)
        self.assertFalse((self.home/'.rcc').exists())
        self.assertEqual(self.file.read_bytes(),self.original)

    def test_confirmation_requires_exact_digits(self):
        for transform in [lambda n:b' '+n+b'\n',lambda n:n+b'\t\n',lambda n:n,lambda n:n+b'1\n']:
            self.file.write_bytes(self.original)
            with subprocess.Popen([mock.BIN,*self.edit,'--apply'],env=self.env,stdin=subprocess.PIPE,
                                  stdout=subprocess.PIPE,stderr=subprocess.PIPE) as p:
                timer=threading.Timer(8,p.kill)
                timer.start()
                try:
                    for line in p.stderr:
                        match=re.match(rb'^Confirm (\d{6}) ',line)
                        if match:
                            break
                    self.assertIsNotNone(match)
                    p.communicate(transform(match[1]),timeout=5)
                    self.assertEqual(p.returncode,2)
                    self.assertEqual(self.file.read_bytes(),self.original)
                finally:
                    timer.cancel()
                    if p.poll() is None:
                        p.kill()

    def test_checkpoint_trailing_garbage_or_null_operation(self):
        checkpoint=self.apply(self.edit)
        path=self.home/'.rcc/checkpoints'/checkpoint
        valid=path.read_bytes()
        for raw in [valid+b'garbage',valid[:-3],json.dumps(dict(json.loads(valid),operation=None)).encode()]:
            path.write_bytes(raw)
            log,_=self.invoke(['restore','a.txt','--root',self.root,checkpoint],2)
            self.assertNotIn('Confirm',log)
            self.assertEqual(self.file.read_bytes(),self.original.replace(b'one',b'two'))

    def test_checkpoint_failure(self):
        (self.home/'.rcc').write_text('occupied')
        log,_=self.invoke(self.edit+['--apply'],2,approve=True)
        self.assertIn('Checkpoint unavailable',log)
        self.assertEqual(self.file.read_bytes(),self.original)
        self.assertEqual(list(self.root.iterdir()),[self.file])

    def test_guarded_store_dir_fails_closed(self):
        store=self.home/'.rcc/checkpoints'
        store.mkdir(parents=True)
        if mock.WIN:
            import ctypes
            from ctypes import wintypes
            create=ctypes.windll.kernel32.CreateFileW
            create.restype=wintypes.HANDLE
            handle=create(str(store),0x40000000,0,None,3,0x02000000,None)
            self.assertNotEqual(handle,ctypes.c_void_p(-1).value)
            release=lambda:ctypes.windll.kernel32.CloseHandle(wintypes.HANDLE(handle))
        else:
            os.chmod(store,0o300)
            release=lambda:os.chmod(store,0o700)
        try:
            log,_=self.invoke(self.edit+['--apply'],2,approve=True)
            self.assertIn('Checkpoint unavailable',log)
            self.assertEqual(self.file.read_bytes(),self.original)
        finally:
            release()
        self.assertEqual([p.name for p in store.iterdir() if p.name.startswith('rcc-')],[])
        checkpoint=self.apply(self.edit)
        self.assertEqual(sorted(p.name for p in store.iterdir()),[checkpoint])
        self.assertEqual(self.file.read_bytes(),self.original.replace(b'one',b'two'))

    @unittest.skipUnless(mock.WIN, 'Windows sharing modes')
    def test_replace_failure_discards_uncommitted_checkpoint(self):
        import ctypes
        from ctypes import wintypes
        create=ctypes.windll.kernel32.CreateFileW
        create.restype=wintypes.HANDLE
        handle=create(str(self.file),0x80000000,1,None,3,0,None)
        self.assertNotEqual(handle,ctypes.c_void_p(-1).value)
        try:
            log,_=self.invoke(self.edit+['--apply'],2,approve=True)
            self.assertIn('Replace failed',log)
            self.assertEqual(self.file.read_bytes(),self.original)
            self.assertEqual(list((self.home/'.rcc/checkpoints').iterdir()),[])
        finally:
            ctypes.windll.kernel32.CloseHandle(wintypes.HANDLE(handle))

    def test_create_conflict(self):
        path=self.root/'new.txt'
        self.invoke(['write','new.txt','--root',self.root,'mine','--apply'],2,True,lambda:path.write_text('external'))
        self.assertEqual(path.read_text(),'external')

    def test_linked_parent(self):
        outside=self.home/'outside'
        outside.mkdir()
        link=self.root/'link'
        if mock.WIN:
            subprocess.run(['cmd','/c','mklink','/J',link,outside],check=True,capture_output=True)
        else:
            link.symlink_to(outside,target_is_directory=True)
        self.invoke(['write','link/new','--root',self.root,'x'],2)
        self.assertFalse((outside/'new').exists())

    def test_agent_target_mismatch(self):
        requests=self.server(tools(frame('Write',dict(file_path='elsewhere',content='x'))))
        log,_=self.invoke(self.online('new.txt'))
        self.assertNotIn('Confirm',log)
        self.assertIn('authorized',requests[1][2]['messages'][-1]['content'])
        self.assertFalse((self.root/'elsewhere').exists())

    def test_agent_edit_and_refresh(self):
        args=dict(file_path='a.txt',old_string='one',new_string='two')
        requests=self.server(mock.read('a.txt')+mock.DONE,tools(frame('Edit',args)),mock.read('a.txt')+mock.DONE)
        log,_=self.invoke(self.online(),approve=True)
        self.assertIn('Checkpoint:',log)
        self.assertEqual(requests[2][2]['messages'][-1]['content'],'Applied')
        self.assertEqual(requests[3][2]['messages'][-1]['content'],'\ufefftwo\r\n中文\r\n')
        self.assertEqual(json.loads(requests[2][2]['messages'][-2]['tool_calls'][0]['function']['arguments']),args)

    def test_agent_edit_requires_fresh_read_after_apply(self):
        # The Edit description promises a refusal unless the target is re-Read after each applied change.
        first=dict(file_path='a.txt',old_string='one',new_string='two')
        second=dict(file_path='a.txt',old_string='two',new_string='three')
        requests=self.server(mock.read('a.txt')+mock.DONE,tools(frame('Edit',first)),tools(frame('Edit',second)))
        log,_=self.invoke(self.online(),approve=True)
        self.assertEqual(log.count('Confirm '),1)
        self.assertEqual(requests[2][2]['messages'][-1]['content'],'Applied')
        self.assertEqual(requests[3][2]['messages'][-1]['content'],'Read the authorized file first')
        self.assertEqual(self.file.read_bytes(),self.original.replace(b'one',b'two'))

    def test_agent_write(self):
        requests=self.server(tools(frame('Write',dict(file_path='new.txt',content='new'))))
        self.invoke(self.online('new.txt'),approve=True)
        self.assertEqual((self.root/'new.txt').read_bytes(),b'new')
        self.assertEqual([x['function']['name'] for x in requests[0][2]['tools']],['Write'])

    def test_agent_write_then_same_write_denied(self):
        write=frame('Write',dict(file_path='new.txt',content='new'))
        requests=self.server(tools(write),tools(write),mock.ANSWER)
        log,_=self.invoke(self.online('new.txt'),approve=True)
        self.assertEqual(log.count('Confirm '),1)
        self.assertEqual((self.root/'new.txt').read_bytes(),b'new')
        self.assertEqual([x['function']['name'] for x in requests[2][2]['tools']],['Read','Edit'])
        self.assertEqual(requests[2][2]['messages'][-1]['content'],'Tool denied')

    def test_agent_read_first_and_single(self):
        edit=frame('Edit',dict(file_path='a.txt',old_string='one',new_string='two'))
        requests=self.server(tools(edit),tools(edit,frame('Read',dict(file_path='a.txt'),1)))
        log,_=self.invoke(self.online())
        self.assertNotIn('Confirm',log)
        self.assertIn('Read',requests[1][2]['messages'][-1]['content'])
        self.assertIn('single',requests[2][2]['messages'][-1]['content'])
        self.assertEqual(self.file.read_bytes(),self.original)

    def test_agent_read_only(self):
        requests=self.server(tools(frame('Write',dict(file_path='other.txt',content='x'))))
        log,_=self.invoke(['-p','try','--root',self.root,'--share-project'])
        self.assertNotIn('Confirm',log)
        self.assertEqual(requests[1][2]['messages'][-1]['content'],'Tool denied')
        self.assertFalse((self.root/'other.txt').exists())

    def test_last_turn_never_offers_write(self):
        proposal=frame('Edit',dict(file_path='a.txt',old_string='one',new_string='two'))
        requests=self.server(*([mock.read('a.txt')+mock.DONE]*7),tools(proposal))
        log,_=self.invoke(self.online(),code=4)
        self.assertNotIn('Confirm ',log)
        self.assertEqual(len(requests),8)
        self.assertEqual(self.file.read_bytes(),self.original)
        self.assertFalse((self.home/'.rcc/checkpoints').exists())

    def test_bom_read_edit_roundtrip(self):
        proposal=frame('Edit',dict(file_path='a.txt',old_string=self.original.decode(),new_string='\ufefftwo\n中文\n'))
        self.server(mock.read('a.txt')+mock.DONE,tools(proposal))
        self.invoke(self.online(),approve=True)
        self.assertEqual(self.file.read_bytes(),self.original.replace(b'one',b'two'))

    def test_partial_commit_warning(self):
        proposal=frame('Write',dict(file_path='new.txt',content='done'))
        self.server(tools(proposal),b'data: invalid\n\n')
        log,_=self.invoke(self.online('new.txt'),code=3,approve=True)
        self.assertIn('Partial completion',log)
        self.assertEqual((self.root/'new.txt').read_bytes(),b'done')

    def test_bom_newline_matrix(self):
        for bom in ['', '\ufeff']:
            for nl in ['\n','\r\n']:
                for tail in ['',nl]:
                    original=bom+'one'+nl+'中文🙂'+tail
                    self.file.write_bytes(original.encode())
                    checkpoint=self.apply(self.edit[:4]+[original,original.replace('one','two')])
                    self.assertEqual(self.file.read_bytes(),original.replace('one','two').encode())
                    self.invoke(['restore','a.txt','--root',self.root,checkpoint,'--apply'],approve=True)
                    self.assertEqual(self.file.read_bytes(),original.encode())


if __name__=='__main__':
    unittest.main()
