"""Cross-process chat contracts. Isolated HOME and synthetic loopback responses."""
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile
import threading
import time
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
                        RCC_PROVIDER='openai',OPENAI_MODEL='mock', OPENAI_API_KEY=mock.KEY,
                        OPENAI_BASE_URL=f'http://127.0.0.1:{s.server_port}/v1')

    def cli(self, *args, text='', code=0, cwd=None, env=None):
        p = subprocess.run([mock.BIN, *args], env=env or self.env, cwd=cwd or self.root,
                           input=text.encode(), capture_output=True, timeout=8)
        self.assertEqual(p.returncode, code, p.stderr)
        return p.stdout.decode(), p.stderr.decode()

    def log(self):
        path, = self.folder.glob('*.jsonl')
        return path

    def contents(self, request):
        return [x['content'] for x in request[2]['messages'] if x['role'] != 'system']

    def messages(self):
        return self.contents(self.server.requests[-1])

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

    def test_export_writes_markdown_and_refuses_overwrite(self):
        target = self.root / 'export note.md'
        out,_ = self.cli(text='first\nsecond\n/export export note.md\n')
        self.assertIn('Exported 2 pairs to export note.md',out)
        content = target.read_text(encoding='utf-8')
        self.assertIn('# rcc session export',content)
        self.assertIn(f'Session: {self.log().stem}',content)
        self.assertIn('Pairs: 2',content)
        self.assertIn('## Question 1\n\nfirst',content)
        self.assertIn('### Answer 1\n\n蓝色',content)
        self.assertIn('## Question 2\n\nsecond',content)
        before = target.read_bytes()
        out,err = self.cli(text='third\n/export export note.md\n')
        self.assertIn('Export destination already exists',err)
        self.assertNotIn('Exported',out)
        self.assertEqual(target.read_bytes(),before)

    def test_export_usage_missing_parent_and_no_save(self):
        out,err = self.cli(text='/export\n/export missing/note.md\n')
        self.assertIn('Usage: /export PATH',err)
        self.assertIn('Export failed',err)
        self.assertNotIn('Exported',out)
        self.assertFalse((self.root/'missing').exists())
        out,err = self.cli('--no-save',text='first\n/export memory.md\n')
        self.assertIn('Exported 1 pairs to memory.md',out)
        content = (self.root/'memory.md').read_text(encoding='utf-8')
        self.assertIn('Session: (new)',content)
        self.assertIn('Pairs: 1',content)
        self.assertIn('## Question 1\n\nfirst',content)
        self.assertFalse(self.folder.exists())

    def test_sessions_prune_keeps_newest_and_protects_current(self):
        _out,err = self.cli(text='/sessions prune\n/sessions prune x\n/sessions prune 100001\n')
        self.assertIn('Usage: /sessions prune KEEP (0..=100000)',err)
        for name in ('older-one','older-two','newest'):
            self.cli(text=name+'\n')
            time.sleep(0.02)
        self.assertEqual(len(list(self.folder.glob('*.jsonl'))),3)
        out,_err = self.cli(text='/sessions prune 1\n')
        self.assertIn('Removed 2 sessions (kept 1, skipped 0 busy)',out)
        self.assertEqual(len(list(self.folder.glob('*.jsonl'))),1)
        out,_err = self.cli(text='/sessions\n')
        self.assertIn('\t1\tnewest',out)
        self.assertNotIn('older-one',out)
        out,_err = self.cli(text='current-one\n/sessions prune 0\n/sessions\n')
        self.assertIn('Removed 1 sessions (kept 1, skipped 0 busy)',out)
        self.assertIn('\t1\tcurrent-one',out)
        self.assertNotIn('newest',out)
        self.assertEqual(len(list(self.folder.glob('*.jsonl'))),1)

    def test_sessions_prune_interactive_dry_run(self):
        for name in ('old-a','old-b','new-c'):
            self.cli(text=name+'\n')
            time.sleep(0.02)
        out,err = self.cli(text='/sessions prune 1 --dry-run\n/sessions prune --dry-run 1\n')
        self.assertIn('Would remove 2 sessions (kept 1, skipped 0 busy)',out)
        self.assertIn('Usage: /sessions prune KEEP (0..=100000) [--dry-run]',err)
        self.assertEqual(len(list(self.folder.glob('*.jsonl'))),3)
        out,_err = self.cli(text='current-one\n/sessions prune 0 --dry-run\n')
        self.assertIn('Would remove 3 sessions (kept 1, skipped 0 busy)',out)
        self.assertEqual(len(list(self.folder.glob('*.jsonl'))),4)
        out,_err = self.cli(text='/sessions prune 1\n')
        self.assertIn('Removed 3 sessions (kept 1, skipped 0 busy)',out)
        self.assertEqual(len(list(self.folder.glob('*.jsonl'))),1)

    def test_sessions_prune_skips_busy_session(self):
        for name in ('old-busy','new-kept'):
            self.cli(text=name+'\n')
            time.sleep(0.02)
        logs = sorted(self.folder.glob('*.jsonl'),key=lambda p:p.stat().st_mtime)
        oldest = logs[0]
        lock = self.folder / (oldest.stem + '.lock')
        lock.write_bytes(b'0')
        handle = lock.open('r+b')
        if os.name == 'nt':
            import msvcrt
            handle.seek(0)
            msvcrt.locking(handle.fileno(),msvcrt.LK_NBLCK,1)
        else:
            import fcntl
            fcntl.flock(handle,fcntl.LOCK_EX|fcntl.LOCK_NB)
        try:
            out,_err = self.cli(text='/sessions prune 1\n')
            self.assertIn('Removed 0 sessions (kept 2, skipped 1 busy)',out)
            self.assertEqual(len(list(self.folder.glob('*.jsonl'))),2)
        finally:
            if os.name == 'nt':
                handle.seek(0)
                msvcrt.locking(handle.fileno(),msvcrt.LK_UNLCK,1)
            else:
                fcntl.flock(handle,fcntl.LOCK_UN)
            handle.close()
        out,_err = self.cli(text='/sessions prune 1\n')
        self.assertIn('Removed 1 sessions (kept 1, skipped 0 busy)',out)
        self.assertEqual(len(list(self.folder.glob('*.jsonl'))),1)

    def test_sessions_prune_cli(self):
        for name in ('old-a','old-b','new-c'):
            self.cli(text=name+'\n')
            time.sleep(0.02)
        out,_err = self.cli('sessions','prune','1')
        self.assertIn('Removed 2 sessions (kept 1, skipped 0 busy)',out)
        self.assertEqual(len(list(self.folder.glob('*.jsonl'))),1)
        out,_err = self.cli('sessions')
        self.assertIn('\t1\tnew-c',out)
        self.assertNotIn('old-a',out)
        for args in (('sessions','prune'),('sessions','prune','x'),('sessions','prune','100001')):
            _out,err = self.cli(*args,code=2)
            self.assertIn('rcc sessions prune KEEP',err)
        self.assertEqual(len(list(self.folder.glob('*.jsonl'))),1)

    def test_sessions_prune_cli_reclaims_lock_sidecars(self):
        # A sidecar left behind without a log (older rcc, or a crash between the two
        # deletions) is reclaimed by the next prune; the kept session keeps its own.
        for name in ('old-a','old-b','new-c'):
            self.cli(text=name+'\n')
            time.sleep(0.02)
        self.cli('sessions','prune','1')
        self.assertEqual(len(list(self.folder.glob('*.jsonl'))),1)
        self.assertEqual(len(list(self.folder.glob('*.lock'))),1,'pruned sessions take their sidecars along')
        orphan = self.folder / 's-0000000000000000.lock'
        orphan.write_bytes(b'0')
        kept = self.folder / (self.log().stem + '.lock')
        out,_err = self.cli('sessions','prune','1')
        self.assertIn('Removed 0 sessions (kept 1, skipped 0 busy)',out)
        self.assertFalse(orphan.exists(),'an orphan sidecar is reclaimed')
        self.assertTrue(kept.exists(),'the kept session keeps its sidecar')

    def test_sessions_prune_cli_dry_run(self):
        for name in ('old-a','old-b','new-c'):
            self.cli(text=name+'\n')
            time.sleep(0.02)
        out,_err = self.cli('sessions','prune','1','--dry-run')
        self.assertIn('Would remove 2 sessions (kept 1, skipped 0 busy)',out)
        self.assertEqual(len(list(self.folder.glob('*.jsonl'))),3)
        logs = sorted(self.folder.glob('*.jsonl'),key=lambda p:p.stat().st_mtime)
        lock = self.folder / (logs[0].stem + '.lock')
        lock.write_bytes(b'0')
        handle = lock.open('r+b')
        if os.name == 'nt':
            import msvcrt
            handle.seek(0)
            msvcrt.locking(handle.fileno(),msvcrt.LK_NBLCK,1)
        else:
            import fcntl
            fcntl.flock(handle,fcntl.LOCK_EX|fcntl.LOCK_NB)
        try:
            out,_err = self.cli('sessions','prune','1','--dry-run')
            self.assertIn('Would remove 1 sessions (kept 2, skipped 1 busy)',out)
            self.assertEqual(len(list(self.folder.glob('*.jsonl'))),3)
            out,_err = self.cli('sessions','prune','1')
            self.assertIn('Removed 1 sessions (kept 2, skipped 1 busy)',out)
            self.assertEqual(len(list(self.folder.glob('*.jsonl'))),2)
        finally:
            if os.name == 'nt':
                handle.seek(0)
                msvcrt.locking(handle.fileno(),msvcrt.LK_UNLCK,1)
            else:
                fcntl.flock(handle,fcntl.LOCK_UN)
            handle.close()
        out,_err = self.cli('sessions','prune','1','--dry-run')
        self.assertIn('Would remove 1 sessions (kept 1, skipped 0 busy)',out)
        out,_err = self.cli('sessions','prune','1')
        self.assertIn('Removed 1 sessions (kept 1, skipped 0 busy)',out)
        self.assertEqual(len(list(self.folder.glob('*.jsonl'))),1)
        for args in (('sessions','prune','1','--bad'),('sessions','prune','--dry-run','1')):
            _out,err = self.cli(*args,code=2)
            self.assertIn('rcc sessions prune KEEP',err)
        self.assertEqual(len(list(self.folder.glob('*.jsonl'))),1)

    def test_sessions_prune_older_than_days(self):
        for name in ('newest','second','third','oldest'):
            self.cli(text=name+'\n')
            time.sleep(0.02)
        paths = {}
        for path in self.folder.glob('*.jsonl'):
            lines = path.read_text(encoding='utf-8').splitlines()
            paths[json.loads(lines[1])['question']] = path
        self.assertEqual(set(paths), {'newest','second','third','oldest'})
        base = int(time.time() * 1000)
        for name, days in (('newest',0),('second',2),('third',4),('oldest',10)):
            path = paths[name]
            lines = path.read_text(encoding='utf-8').splitlines()
            out = [lines[0]]
            for line in lines[1:]:
                pair = json.loads(line)
                pair['at'] = base - days * 86_400_000
                out.append(json.dumps(pair, ensure_ascii=False))
            path.write_bytes(('\n'.join(out)+'\n').encode('utf-8'))

        # KEEP=1 protects newest; second is young enough to stay beyond KEEP; third and oldest go.
        out,_ = self.cli('sessions','prune','1','--dry-run','--older-than','3')
        self.assertIn('Would remove 2 sessions (kept 2, skipped 0 busy)',out)
        self.assertEqual(len(list(self.folder.glob('*.jsonl'))),4)
        # KEEP=3 protects the aged third; only oldest is still a candidate.
        out,_ = self.cli('sessions','prune','3','--older-than','3','--dry-run')
        self.assertIn('Would remove 1 sessions (kept 3, skipped 0 busy)',out)
        for args in (('sessions','prune','0','--older-than','0'),
                     ('sessions','prune','0','--older-than','36501'),
                     ('sessions','prune','0','--older-than','x'),
                     ('sessions','prune','0','--older-than'),
                     ('sessions','prune','0','--older-than','3','extra'),
                     ('sessions','prune','0','--dry-run','--dry-run')):
            _out,err = self.cli(*args,code=2)
            self.assertIn('rcc sessions prune KEEP',err)
        self.assertEqual(len(list(self.folder.glob('*.jsonl'))),4)
        out,_ = self.cli('sessions','prune','3','--older-than','3')
        self.assertIn('Removed 1 sessions (kept 3, skipped 0 busy)',out)
        self.assertEqual(len(list(self.folder.glob('*.jsonl'))),3)
        out,_ = self.cli('sessions','prune','1','--older-than','3')
        self.assertIn('Removed 1 sessions (kept 2, skipped 0 busy)',out)
        self.assertEqual(len(list(self.folder.glob('*.jsonl'))),2)

        out,err = self.cli(text='/sessions prune 0 --older-than 1 --dry-run\n'
                                '/sessions prune 0 --older-than 4 --dry-run\n'
                                '/sessions prune 0 --older-than 0\n'
                                '/sessions prune 0 --dry-run --dry-run\n')
        self.assertIn('Would remove 1 sessions (kept 1, skipped 0 busy)',out)
        self.assertIn('Would remove 0 sessions (kept 2, skipped 0 busy)',out)
        self.assertIn('Usage: /sessions prune KEEP (0..=100000)',err)
        self.assertEqual(len(list(self.folder.glob('*.jsonl'))),2)
        out,err = self.cli(text='/sessions prune 0 --older-than 1\n/sessions\n')
        self.assertIn('Removed 1 sessions (kept 1, skipped 0 busy)',out)
        self.assertIn('\t1\tnewest',out)
        self.assertNotIn('second',out)
        self.assertEqual(len(list(self.folder.glob('*.jsonl'))),1)

    def test_save_failure_continues_in_memory(self):
        (self.home / '.rcc').mkdir()
        (self.home / '.rcc' / 'sessions').write_text('not a directory', encoding='utf-8')
        out, err = self.cli(text='first\nsecond\n/exit\n')
        self.assertEqual(out, '蓝色\n蓝色\n')
        self.assertEqual(err.count('session save failed'), 1, err)
        self.assertIn('continuing in memory without saving', err)
        self.assertEqual(self.messages(), ['first', '蓝色', 'second'])
        self.assertEqual((self.home / '.rcc' / 'sessions').read_text(encoding='utf-8'),
                         'not a directory')

    def recover_after_warning(self, proc, block):
        """Drive `proc` until the save-failure warning lands, then lift the block.

        Returns the stderr consumed so far; `communicate()` only yields the rest."""
        head = b''
        timer = threading.Timer(8, proc.kill)
        timer.start()
        try:
            while line := proc.stderr.readline():
                head += line
                if b'session save failed' in line:
                    break
            block()
        finally:
            timer.cancel()
        return head

    def test_save_retry_creates_log_after_storage_recovers(self):
        (self.home / '.rcc').mkdir()
        block = self.home / '.rcc' / 'sessions'
        block.write_text('not a directory', encoding='utf-8')
        with subprocess.Popen([mock.BIN], env=self.env, cwd=self.root, stdin=subprocess.PIPE,
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE) as p:
            p.stdin.write(b'first\nsecond\n')
            p.stdin.flush()
            def lift():
                block.unlink()
                block.mkdir()
            head = self.recover_after_warning(p, lift)
            p.stdin.write(b'/save\nthird\n/exit\n')
            p.stdin.flush()
            out, tail = p.communicate(timeout=8)
            out, err = out.decode(), (head + tail).decode()
        self.assertEqual(p.returncode, 0, err)
        self.assertEqual(out, '蓝色\n蓝色\n蓝色\n')
        self.assertEqual(err.count('session save failed'), 1, err)
        self.assertNotIn('save failed again', err)
        self.assertRegex(err, r'Saved 2 pairs to new session (s-[0-9A-Za-z]{16})\r?\n')
        self.assertEqual(len(self.log().read_bytes().splitlines()), 4)
        self.cli('--resume', text='check\n')
        self.assertEqual(self.messages(), ['first','蓝色','second','蓝色','third','蓝色','check'])

    def test_save_retry_appends_after_storage_recovers(self):
        self.cli(text='first\n')
        path = self.log()
        before = path.read_bytes()
        os.chmod(path, 0o444)
        with subprocess.Popen([mock.BIN, '--resume', path.stem], env=self.env, cwd=self.root,
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                              stderr=subprocess.PIPE) as p:
            p.stdin.write(b'second\n')
            p.stdin.flush()
            head = self.recover_after_warning(p, lambda: os.chmod(path, 0o666))
            p.stdin.write(b'/save\nthird\n/exit\n')
            p.stdin.flush()
            out, tail = p.communicate(timeout=8)
            out, err = out.decode(), (head + tail).decode()
        self.assertEqual(p.returncode, 0, err)
        self.assertEqual(out, '蓝色\n蓝色\n')
        self.assertEqual(err.count('session save failed'), 1, err)
        self.assertNotIn('save failed again', err)
        self.assertIn(f'Saved 1 pairs to session {path.stem}', err)
        after = path.read_bytes()
        self.assertTrue(after.startswith(before))
        self.assertEqual(len(after.splitlines()), 4)
        self.cli('--resume', text='check\n')
        self.assertEqual(self.messages(), ['first','蓝色','second','蓝色','third','蓝色','check'])

    def test_save_without_failure_is_a_no_op(self):
        out, err = self.cli(text='one\n/save\ntwo\n')
        self.assertEqual(out, '蓝色\n蓝色\n')
        self.assertIn('Session is already being saved', err)
        self.assertNotIn('Saved', err)
        self.assertEqual(len(self.log().read_bytes().splitlines()), 3)
        logs = set(self.folder.glob('*.jsonl'))
        _, err = self.cli('--no-save', text='one\n/save\n')
        self.assertIn('Saving is disabled by --no-save', err)
        self.assertEqual(set(self.folder.glob('*.jsonl')), logs)

    def test_save_snapshot_to_alternative_path_and_resume(self):
        out, err = self.cli(text='first\nsecond\n/save backup note.jsonl\n/exit\n')
        self.assertTrue(out.startswith('蓝色\n蓝色\nSaved 2 pairs to backup note.jsonl '), out)
        match = re.search(r'Saved 2 pairs to backup note\.jsonl \(session (s-[0-9A-Za-z]{16})\); resume with: rcc --resume backup note\.jsonl', out)
        self.assertIsNotNone(match, out)
        sid = match.group(1)
        original = self.log()
        snapshot = self.root / 'backup note.jsonl'
        original_lines = original.read_bytes().splitlines()
        snapshot_lines = snapshot.read_bytes().splitlines()
        self.assertEqual(len(original_lines), 3)
        self.assertEqual(len(snapshot_lines), 3)
        meta = json.loads(snapshot_lines[0])
        self.assertEqual(meta['id'], sid)
        self.assertEqual(meta['version'], 1)
        self.assertTrue(os.path.samefile(meta['cwd'], self.root))
        self.assertEqual(meta['model'], 'mock')
        self.assertTrue(meta['endpoint'].startswith('http://127.0.0.1:'))
        self.assertTrue(meta['endpoint'].endswith('/v1/chat/completions'))
        self.assertEqual(json.loads(original_lines[0])['id'], original.stem)
        out, err = self.cli('--resume', 'backup note.jsonl', text='third\n/exit\n')
        self.assertEqual(out, '蓝色\n')
        self.assertIn('Resumed:', err)
        self.assertEqual(len(snapshot.read_bytes().splitlines()), 4)
        self.assertEqual(len(original.read_bytes().splitlines()), 3)
        self.assertEqual(self.messages(), ['first', '蓝色', 'second', '蓝色', 'third'])
        out, err = self.cli(text='/resume backup note.jsonl\n/history\n/exit\n')
        self.assertIn('Resumed:', err)
        self.assertIn('1: first', out)
        self.assertIn('3: third', out)
        self.assertNotIn(sid, self.cli('sessions')[0])

    def test_save_snapshot_refuses_overwrite_no_save_and_empty(self):
        out, err = self.cli(text='first\n/save backup.jsonl\n/exit\n')
        self.assertTrue(out.startswith('蓝色\nSaved 1 pairs to backup.jsonl '), out)
        snapshot = self.root / 'backup.jsonl'
        before = snapshot.read_bytes()
        self.assertEqual(len(before.splitlines()), 2)
        out, err = self.cli('--resume', 'backup.jsonl', text='/save backup.jsonl\n/exit\n')
        self.assertEqual(out, '')
        self.assertIn('Save destination already exists', err)
        self.assertEqual(snapshot.read_bytes(), before)
        out, err = self.cli('--no-save', text='first\n/save x.jsonl\n/exit\n')
        self.assertEqual(out, '蓝色\n')
        self.assertIn('Saving is disabled by --no-save', err)
        self.assertFalse((self.root / 'x.jsonl').exists())
        out, err = self.cli(text='/save empty.jsonl\n/exit\n')
        self.assertEqual(out, '')
        self.assertIn('No pairs to save', err)
        self.assertFalse((self.root / 'empty.jsonl').exists())
        out, err = self.cli(text='first\n/save missing/note.jsonl\n/exit\n')
        self.assertEqual(out, '蓝色\n')
        self.assertIn('Save failed', err)
        self.assertFalse((self.root / 'missing').exists())

    def test_save_snapshot_rescues_degraded_session(self):
        (self.home / '.rcc').mkdir()
        block = self.home / '.rcc' / 'sessions'
        block.write_text('not a directory', encoding='utf-8')
        out, err = self.cli(text='first\nsecond\n/save rescue.jsonl\n/exit\n')
        self.assertTrue(out.startswith('蓝色\n蓝色\nSaved 2 pairs to rescue.jsonl '), out)
        self.assertEqual(err.count('session save failed'), 1, err)
        snapshot = self.root / 'rescue.jsonl'
        self.assertEqual(len(snapshot.read_bytes().splitlines()), 3)
        self.assertEqual(block.read_text(encoding='utf-8'), 'not a directory')
        out, err = self.cli('--resume', 'rescue.jsonl', text='third\n/exit\n')
        self.assertEqual(out, '蓝色\n')
        self.assertIn('Resumed:', err)
        self.assertEqual(len(snapshot.read_bytes().splitlines()), 4)
        self.assertEqual(self.messages(), ['first', '蓝色', 'second', '蓝色', 'third'])

    def test_save_snapshot_rescues_externally_changed_session(self):
        self.cli(text='first\n')
        path = self.log()
        os.chmod(path, 0o444)
        with subprocess.Popen([mock.BIN, '--resume', path.stem], env=self.env, cwd=self.root,
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                              stderr=subprocess.PIPE) as p:
            p.stdin.write(b'second\n')
            p.stdin.flush()
            head = self.recover_after_warning(p, lambda: os.chmod(path, 0o666))
            with path.open('ab') as changed:
                changed.write(b'{}\n')
            p.stdin.write(b'/save rescue.jsonl\n/exit\n')
            p.stdin.flush()
            out, tail = p.communicate(timeout=8)
            out, err = out.decode(), (head + tail).decode()
        self.assertEqual(p.returncode, 0, err)
        self.assertTrue(out.startswith('蓝色\nSaved 2 pairs to rescue.jsonl '), out)
        self.assertIn('session save failed', err)
        self.assertNotIn('save failed again', err)
        snapshot = self.root / 'rescue.jsonl'
        self.assertEqual(len(snapshot.read_bytes().splitlines()), 3)
        self.assertIn(b'{}\n', path.read_bytes())
        out, err = self.cli('--resume', 'rescue.jsonl', text='third\n/exit\n')
        self.assertEqual(out, '蓝色\n')
        self.assertIn('Resumed:', err)
        self.assertEqual(len(snapshot.read_bytes().splitlines()), 4)
        self.assertEqual(self.messages(), ['first', '蓝色', 'second', '蓝色', 'third'])

    def test_save_snapshot_path_lock_is_busy(self):
        self.cli(text='first\n/save backup.jsonl\n')
        with subprocess.Popen([mock.BIN, '--resume', 'backup.jsonl'], env=self.env, cwd=self.root,
                              stdin=subprocess.PIPE, stderr=subprocess.PIPE) as p:
            timer = threading.Timer(8, p.kill)
            timer.start()
            try:
                self.assertIn(b'Resumed:', p.stderr.readline() + p.stderr.readline())
                self.assertIn('busy', self.cli('--resume', 'backup.jsonl', code=2)[1])
            finally:
                timer.cancel()
                p.communicate(b'/exit\n', timeout=3)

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
        last=self.server.requests[-1][2]
        self.assertEqual([t['function']['name'] for t in last.get('tools',[])],['Skill'])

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

    def test_many_short_pairs(self):
        self.cli(text='first\n')
        path=self.log()
        header=path.read_bytes().splitlines(keepends=True)[0]
        row=b'{"question":"q","answer":"a","at":1,"usage":{"tokens":0,"missing":0}}\n'
        path.write_bytes(header+row*100000)
        self.cli('--resume',path.stem,text='extra\n',code=2)
        with path.open('ab') as f:
            f.write(row)
        _,err=self.cli('--resume',path.stem,text='/exit\n',code=2)
        self.assertIn('100000',err)
        self.assertEqual(len(self.server.requests),1)
        self.assertEqual(path.stat().st_size,len(header)+len(row)*100001)

    def test_same_size_change(self):
        self.cli(text='first\n')
        path=self.log()
        def change():
            path.write_bytes(path.read_bytes().replace(b'first',b'other'))
            os.utime(path,(1600000000,1600000000))
            return mock.ANSWER
        self.server.responses=[(200,change)]
        _,err=self.cli('--resume',path.stem,text='next\n',code=2)
        self.assertIn('changed',err)
        self.assertNotIn(b'next',path.read_bytes())

    def test_repair_and_continue(self):
        self.cli(text='one\n')
        path=self.log()
        path.write_bytes(path.read_bytes()+b'broken')
        self.cli('--resume',path.stem,text='two\nthree\n')
        self.assertEqual([json.loads(line)['question'] for line in path.read_bytes().splitlines()[1:]],['one','two','three'])

    def test_resume_without_new_answer_preserves_tail(self):
        self.cli(text='first\n')
        path=self.log()
        original=path.read_bytes()+b'{"partial":'
        path.write_bytes(original)
        self.cli('--resume',path.stem,text='/history\n/exit\n')
        self.assertEqual(path.read_bytes(),original)
        self.env['OPENAI_MODEL']='changed'
        self.cli('--resume',path.stem,text='followup\n',code=2)
        self.assertEqual(path.read_bytes(),original)

    def test_external_append_is_not_overwritten(self):
        self.cli(text='first\n')
        path=self.log()
        original=path.read_bytes()
        def external_change():
            with path.open('ab') as f:
                f.write(b'external')
            return mock.ANSWER
        self.server.responses=[(200,external_change)]
        _,err=self.cli('--resume',path.stem,text='question\n',code=2)
        self.assertIn('changed',err)
        self.assertEqual(path.read_bytes(),original+b'external')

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

    def test_refusal_is_visible_in_history(self):
        wire=mock.event(dict(refusal='not '),None)+mock.event(dict(refusal='available'),'stop')+mock.DONE
        self.server.responses.insert(0,(200,wire))
        out,_=self.cli(text='first\nsecond\n')
        self.assertIn('not available',out)
        self.assertEqual(self.messages(),['first','not available','second'])

    def test_empty_answer_not_committed(self):
        self.server.responses.insert(0,(200,mock.event(dict(content='  '),'stop')+mock.DONE))
        _,err=self.cli(text='empty\nretry\n')
        self.assertIn('not saved',err)
        self.assertEqual(self.messages(),['retry'])

    def test_incompatible_switch_is_transactional(self):
        self.cli(text='old\n')
        sid=self.log().stem
        self.env['OPENAI_MODEL']='other'
        _,err=self.cli(text=f'current\n/resume {sid}\nnext\n')
        self.assertNotIn('Resumed:',err)
        self.assertIn('changed',err)
        self.assertEqual(self.messages(),['current','蓝色','next'])

    def test_pipe_last_task_failure(self):
        self.server.responses=[(503,b'')]
        self.cli('--no-save',text='fail\n/exit\n',code=5)

    def test_pipe_oversized_input(self):
        _,err=self.cli('--no-save',text='x'*65537+'\n',code=2)
        self.assertIn('64 KiB',err)
        self.assertFalse(self.server.requests)

    def test_long_denial_not_replayed_as_prompt(self):
        call=dict(index=0,id='a',type='function',function=dict(name='Write',arguments=json.dumps(dict(file_path='draft',content='draft'))))
        self.server.responses.insert(0,(200,mock.event(dict(tool_calls=[call]),'tool_calls')+mock.DONE))
        self.cli('chat','--no-save','--root','.','--allow-edit','draft',text='write\n'+'n'*80+'\n/exit\n')
        self.assertEqual(len(self.server.requests),2)
        self.assertFalse((self.root/'draft').exists())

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

    def test_compact_is_local_and_reversible(self):
        original='早期问题'*120
        out,_=self.cli(text=f'{original}\nsecond\nthird\n/compact\nnext\n/compact off\nlast\n/context\n')
        self.assertIn('mode=compact',out)
        self.assertIn('excerpts=1',out)
        self.assertIn('mode=auto',out)
        self.assertRegex(out,r'last_request_estimate=[1-9]')
        self.assertRegex(out,r'context_percent=\d+%')
        self.assertIn('context_hint=',out)
        self.assertEqual(len(self.server.requests),5)
        compact=self.server.requests[3]
        content=self.contents(compact)[0]
        self.assertIn('History summary (local excerpts only',content)
        for field in ['Objective:','Details:','Completed:','Active:','Blocked:','Next Move:','Relevant Files:']:
            self.assertIn(field,content)
        self.assertNotIn(original,content)
        self.assertIn('second',content)
        self.assertEqual(self.messages()[0],original)
        self.assertEqual(json.loads(self.log().read_bytes().splitlines()[1])['question'],original)
        pairs=[json.loads(line) for line in self.log().read_bytes().splitlines()[1:]]
        self.assertTrue(pairs[3]['compressed'])
        self.assertNotIn('compressed',pairs[4])

    def test_compact_keeps_user_words_verbatim(self):
        # ~37 estimated tokens: above the old 32-token cap, far below USER_WORDS.
        words='请把 src/session.rs 里的 retry_save 改成失败时不推进 persisted，并补一个 log 为 None 的测试'
        # A long answer makes compaction worthwhile; with short pairs the selector
        # correctly declines because the excerpt would exceed the original.
        self.server.responses[0]=(200,mock.event(dict(content='答'*400),'stop')+mock.DONE)
        self.cli(text=f'{words}\nsecond\nthird\n/compact\nnext\n')
        content=self.contents(self.server.requests[3])[0]
        self.assertIn('History summary',content)
        self.assertIn('user words verbatim',content)
        self.assertIn(f'- Q: {words}\n',content)
        self.assertNotIn('Objective:',content)
        self.assertNotIn('答'*400,content)

    def test_pair_optional_metadata(self):
        (self.root/'a.txt').write_text('x')
        self.server.responses=[(200,mock.read('a.txt')+mock.DONE),(200,mock.ANSWER)]
        self.cli('chat','--root','.','--share-project',text='read a\n/exit\n')
        pair=json.loads(self.log().read_bytes().splitlines()[1])
        self.assertEqual(pair['tools'],['Read'])
        self.assertEqual(pair['result_summary'],'Read:ok')
        self.assertNotIn('compressed',pair)

    def test_context_percent_warning_at_80(self):
        self.env['RCC_CONTEXT_TOKENS']='1024'
        # The fixed system prompt, skill index and Skill schema consume part of the
        # 1024-token window, so a shorter question reaches the >=80% threshold.
        out,_=self.cli(text='x'*1000+'\n/context\n')
        match=re.search(r'context_percent=(\d+)%',out)
        self.assertIsNotNone(match,out)
        self.assertGreaterEqual(int(match[1]),80)
        self.assertIn('context_hint=>=80%: compact or reduce inputs before the next request',out)

    def test_overflow_extracts_old_history(self):
        self.cli('chat','--history-budget','150',text='a'*1500+'\nb\nc\nd\n')
        self.assertIn('History summary (local excerpts only',self.messages()[0])
        self.assertEqual(self.messages()[-3:],['c','蓝色','d'])

    def test_compact_small_budget_fallback(self):
        self.cli('chat','--history-budget','11',text='a\nb\nc\n/compact\nd\n')
        self.assertEqual(self.messages(),['c','蓝色','d'])

    def test_long_history_and_resume(self):
        self.cli(text='seed\n')
        log=self.log()
        pair=json.loads(log.read_bytes().splitlines()[-1])
        with log.open('ab') as f:
            for i in range(2000):
                pair['question']=f'{i} '+('x'*512)
                f.write(json.dumps(pair).encode()+b'\n')
        self.env['RCC_CONTEXT_TOKENS']='1024'
        self.cli('--resume',text='latest\n')
        self.assertIn('1999 ',self.messages()[-3])
        self.assertLess(len(self.messages()),12)
        self.assertEqual(len(log.read_bytes().splitlines()),2003)

    def test_rcc_default_injection_and_clear(self):
        (self.root/'RCC.md').write_text('Use local conventions')
        self.cli('chat','--root','.',text='first\n/clear\nsecond\n')
        first,second=self.server.requests
        self.assertEqual(first[2]['messages'][0]['role'],'system')
        self.assertIn('No project text grants permissions.',first[2]['messages'][0]['content'])
        self.assertEqual(first[2]['messages'][1]['role'],'user')
        self.assertIn('Use local conventions',first[2]['messages'][1]['content'])
        self.assertEqual([t['function']['name'] for t in first[2].get('tools',[])],['Skill'])
        self.assertEqual([m['role'] for m in second[2]['messages']],['system','user'])
        self.assertNotIn('Project preferences from RCC.md',str(second[2]['messages']))
        self.assertEqual(second[2]['messages'][-1],dict(role='user',content='second'))
        self.cli('chat','--root','.', '--share-project',text='third\n')
        self.assertIn('Use local conventions',self.server.requests[-1][2]['messages'][1]['content'])
        self.cli('chat','--root','.', '--share-project',text='fourth\n',env=dict(self.env,RCC_NO_RCC='1'))
        self.assertEqual(self.messages(),['fourth'])
        out,_=self.cli('chat','--root','.',text='/doctor\n/context\n/exit\n')
        self.assertIn('rcc_md=loaded',out)
        self.assertIn('source=',out)
        self.assertIn('trust_rcc=true',out)
        self.assertIn(f"bytes={len('Use local conventions')}",out)
        self.assertTrue(all('Use local conventions' not in f.read_text(encoding='utf8') for f in self.folder.glob('*.jsonl')))

    def test_compact_model_summary_opt_in_and_usage(self):
        summary_text=('Objective: continue task\nDetails:\n- alpha\nCompleted: none\n'
                      'Active: second\nBlocked: none\nNext Move: continue\nRelevant Files: none')
        summary_reply=mock.event(dict(content=summary_text),'stop')+mock.DONE
        self.server.responses=[(200,mock.ANSWER)]*3+[(200,summary_reply),(200,mock.ANSWER)]
        out,err=self.cli(text='first\nsecond\nthird\n/compact model\nnext\n/usage\n/context\n')
        self.assertIn('Model summary ready: 1 older pairs summarized',out)
        self.assertIn('mode=compact+model',out)
        self.assertIn('excerpts=1',out)
        self.assertIn('missing_requests=5',out)
        self.assertEqual(len(self.server.requests),5)
        summary_request=self.server.requests[3][2]
        self.assertNotIn('tools',summary_request)
        self.assertEqual(len(summary_request['messages']),1)
        prompt=summary_request['messages'][0]['content']
        self.assertIn('Earlier conversation:',prompt)
        self.assertIn('- Q: first',prompt)
        self.assertNotIn('second',prompt)
        compact=self.contents(self.server.requests[4])
        self.assertTrue(compact[0].startswith('History summary (model-generated; older pairs summarized; one model call):'))
        self.assertIn('Objective: continue task',compact[0])
        self.assertIn('second',compact[0])
        self.assertIn('third',compact[2])
        self.assertNotIn('first','\n'.join(compact))
        self.assertEqual(len(self.log().read_bytes().splitlines()),5)
        pairs=[json.loads(line) for line in self.log().read_bytes().splitlines()[1:]]
        self.assertTrue(pairs[3]['compressed'])

    def test_compact_model_failure_falls_back_to_local_excerpts(self):
        long_answer=mock.event(dict(content='答'*400),'stop')+mock.DONE
        self.server.responses=[(200,long_answer),(200,mock.ANSWER),(200,mock.ANSWER),(500,b''),(200,mock.ANSWER)]
        out,err=self.cli(text='first\nsecond\nthird\n/compact model\nnext\n/context\n')
        self.assertIn('Model summary failed',err)
        self.assertIn('using local excerpts',err)
        self.assertNotIn('mode=compact+model',out)
        self.assertIn('mode=compact',out)
        self.assertEqual(len(self.server.requests),5)
        self.assertIn('History summary (local excerpts only',self.contents(self.server.requests[4])[0])
        self.assertIn('- Q: first',self.contents(self.server.requests[4])[0])
        self.assertNotIn('答'*400,self.contents(self.server.requests[4])[0])

    def test_compact_model_merge_updates_summary(self):
        first_summary=('Objective: initial pass\nDetails:\n- alpha\nCompleted: none\n'
                       'Active: start\nBlocked: none\nNext Move: continue\nRelevant Files: none')
        second_summary=('Objective: merged pass\nDetails:\n- alpha\n- beta\nCompleted: none\n'
                        'Active: third\nBlocked: none\nNext Move: continue\nRelevant Files: none')
        first_reply=mock.event(dict(content=first_summary),'stop')+mock.DONE
        second_reply=mock.event(dict(content=second_summary),'stop')+mock.DONE
        self.server.responses=([(200,mock.ANSWER)]*3+[(200,first_reply),(200,mock.ANSWER),
                               (200,second_reply),(200,mock.ANSWER)])
        out,err=self.cli(text='first\nsecond\nthird\n/compact model\nfourth\n/compact model\n'
                             '/compact model\nfifth\n/usage\n/context\n')
        self.assertIn('Model summary ready: 1 older pairs summarized',out)
        self.assertIn('Model summary updated: 1 newer pairs merged (2 older pairs summarized)',out)
        self.assertIn('Model summary already covers all older pairs',out)
        self.assertIn('missing_requests=7',out)
        self.assertIn('mode=compact+model',out)
        self.assertIn('excerpts=2',out)
        self.assertIn('summary_pairs=2',out)
        self.assertIn('summary_used=true',out)
        self.assertIn('summary_tokens=',out)
        self.assertEqual(len(self.server.requests),7)
        fresh=self.server.requests[3][2]
        self.assertNotIn('tools',fresh)
        self.assertIn('Earlier conversation:',fresh['messages'][0]['content'])
        self.assertNotIn('Previous summary:',fresh['messages'][0]['content'])
        merged=self.server.requests[5][2]
        self.assertNotIn('tools',merged)
        prompt=merged['messages'][0]['content']
        self.assertIn('Previous summary:',prompt)
        self.assertIn('Objective: initial pass',prompt)
        self.assertIn('Newer conversation to merge:',prompt)
        self.assertIn('- Q: second',prompt)
        self.assertNotIn('- Q: third',prompt)
        self.assertNotIn('- Q: fourth',prompt)
        compact=self.contents(self.server.requests[6])
        self.assertTrue(compact[0].startswith('History summary (model-generated; older pairs summarized; one model call):'))
        self.assertIn('Objective: merged pass',compact[0])
        self.assertIn('third',compact[0])
        self.assertIn('fourth',compact[2])
        self.assertNotIn('second','\n'.join(compact))
        pairs=[json.loads(line) for line in self.log().read_bytes().splitlines()[1:]]
        self.assertTrue(pairs[4]['compressed'])

    def test_compact_model_merge_failure_keeps_previous_summary(self):
        first_summary=('Objective: initial pass\nDetails:\n- alpha\nCompleted: none\n'
                       'Active: start\nBlocked: none\nNext Move: continue\nRelevant Files: none')
        first_reply=mock.event(dict(content=first_summary),'stop')+mock.DONE
        self.server.responses=([(200,mock.ANSWER)]*3+[(200,first_reply),(200,mock.ANSWER),
                               (500,b''),(200,mock.ANSWER)])
        out,err=self.cli(text='first\nsecond\nthird\n/compact model\nfourth\n/compact model\n'
                             'fifth\n/context\n')
        self.assertIn('Model summary update failed',err)
        self.assertIn('keeping previous model summary',err)
        self.assertIn('mode=compact+model',out)
        self.assertEqual(len(self.server.requests),7)
        self.assertIn('Previous summary:',self.server.requests[5][2]['messages'][0]['content'])
        compact=self.contents(self.server.requests[6])
        self.assertTrue(compact[0].startswith('History summary (model-generated; older pairs summarized; one model call):'))
        self.assertIn('Objective: initial pass',compact[0])
        self.assertIn('second',compact[0])
        self.assertNotIn('first','\n'.join(compact))

    def test_compact_model_refresh_regenerates_summary(self):
        first_summary=('Objective: initial pass\nDetails:\n- alpha\nCompleted: none\n'
                       'Active: start\nBlocked: none\nNext Move: continue\nRelevant Files: none')
        refreshed=('Objective: refreshed pass\nDetails:\n- gamma\nCompleted: none\n'
                   'Active: start\nBlocked: none\nNext Move: continue\nRelevant Files: none')
        first_reply=mock.event(dict(content=first_summary),'stop')+mock.DONE
        refreshed_reply=mock.event(dict(content=refreshed),'stop')+mock.DONE
        self.server.responses=([(200,mock.ANSWER)]*3+[(200,first_reply),(200,refreshed_reply),(200,mock.ANSWER)])
        out,err=self.cli(text='first\nsecond\nthird\n/compact model\n/compact model refresh\nfourth\n/context\n')
        self.assertIn('Model summary ready: 1 older pairs summarized',out)
        self.assertIn('Model summary refreshed: 1 older pairs summarized',out)
        self.assertIn('mode=compact+model',out)
        self.assertIn('summary_pairs=1',out)
        self.assertIn('summary_used=true',out)
        self.assertEqual(len(self.server.requests),6)
        refresh=self.server.requests[4][2]
        self.assertNotIn('tools',refresh)
        prompt=refresh['messages'][0]['content']
        self.assertIn('Earlier conversation:',prompt)
        self.assertIn('- Q: first',prompt)
        self.assertNotIn('Previous summary:',prompt)
        compact=self.contents(self.server.requests[5])
        self.assertTrue(compact[0].startswith('History summary (model-generated; older pairs summarized; one model call):'))
        self.assertIn('Objective: refreshed pass',compact[0])
        self.assertIn('second',compact[0])
        self.assertIn('third',compact[2])
        self.assertNotIn('first','\n'.join(compact))

    def test_compact_model_refresh_failure_keeps_previous_summary(self):
        first_summary=('Objective: initial pass\nDetails:\n- alpha\nCompleted: none\n'
                       'Active: start\nBlocked: none\nNext Move: continue\nRelevant Files: none')
        first_reply=mock.event(dict(content=first_summary),'stop')+mock.DONE
        self.server.responses=([(200,mock.ANSWER)]*3+[(200,first_reply),(500,b''),(200,mock.ANSWER)])
        out,err=self.cli(text='first\nsecond\nthird\n/compact model\n/compact model refresh\nfourth\n/context\n')
        self.assertIn('Model summary refresh failed',err)
        self.assertIn('keeping previous model summary',err)
        self.assertIn('mode=compact+model',out)
        self.assertIn('summary_pairs=1',out)
        self.assertIn('summary_used=true',out)
        self.assertEqual(len(self.server.requests),6)
        compact=self.contents(self.server.requests[5])
        self.assertTrue(compact[0].startswith('History summary (model-generated; older pairs summarized; one model call):'))
        self.assertIn('Objective: initial pass',compact[0])
        self.assertIn('second',compact[0])
        self.assertNotIn('first','\n'.join(compact))

    def test_context_no_model(self):
        del self.env['OPENAI_API_KEY']
        out,_=self.cli('--no-save', text='/context\n/compact\n/compact off\n/compact model\n/compact model refresh\n')
        self.assertIn('input_limit=',out)
        self.assertNotIn('summary_pairs=',out)
        self.assertNotIn('summary_used=',out)
        self.assertFalse(self.server.requests)


if __name__=='__main__':
    unittest.main()
