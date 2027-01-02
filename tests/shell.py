"""Shell v0 contracts: explicit authorization, approval, bounds and process-tree cleanup."""
import ctypes
import json
import os
from pathlib import Path
import re
import signal
import subprocess
import sys
import tempfile
import threading
import time
import unittest

# Run as a script (`--isolated`): the tests directory is on sys.path only without safe-path mode.
sys.path.insert(0, str(Path(__file__).resolve().parent))
import network as mock


def frame(name, args, index=0):
    return dict(index=index, id=f'm{index}', type='function',
                function=dict(name=name, arguments=json.dumps(args)))


def tools(*calls):
    return mock.event(dict(tool_calls=list(calls)), 'tool_calls') + mock.DONE


def alive(pid):
    if mock.WIN:
        handle = ctypes.windll.kernel32.OpenProcess(0x1000, False, pid)
        if not handle:
            return False
        try:
            code = ctypes.c_ulong()
            if not ctypes.windll.kernel32.GetExitCodeProcess(handle, ctypes.byref(code)):
                return False
            return code.value == 259
        finally:
            ctypes.windll.kernel32.CloseHandle(handle)
    try:
        os.kill(pid, 0)
        return True
    except ProcessLookupError:
        return False
    except PermissionError:
        return True


def label_sddl(path):
    """The mandatory label of `path` as SDDL, e.g. 'S:(ML;OICI;NW;;;LW)'; '' when it has no SACL."""
    advapi32 = ctypes.WinDLL('advapi32', use_last_error=True)
    advapi32.GetNamedSecurityInfoW.argtypes = (
        [ctypes.c_wchar_p, ctypes.c_int, ctypes.c_uint] + [ctypes.c_void_p] * 4
        + [ctypes.POINTER(ctypes.c_void_p)])
    advapi32.GetNamedSecurityInfoW.restype = ctypes.c_uint
    advapi32.ConvertSecurityDescriptorToStringSecurityDescriptorW.argtypes = (
        [ctypes.c_void_p, ctypes.c_uint, ctypes.c_uint,
         ctypes.POINTER(ctypes.c_void_p), ctypes.c_void_p])
    kernel32 = ctypes.WinDLL('kernel32')
    kernel32.LocalFree.argtypes = [ctypes.c_void_p]
    descriptor = ctypes.c_void_p()
    # SE_FILE_OBJECT, LABEL_SECURITY_INFORMATION: readable without SeSecurityPrivilege.
    status = advapi32.GetNamedSecurityInfoW(str(path), 1, 0x10, None, None, None, None,
                                            ctypes.byref(descriptor))
    if status:
        raise ctypes.WinError(status)
    try:
        text = ctypes.c_void_p()
        # SDDL_REVISION_1 | SDDL_SACL | LABEL_SECURITY_INFORMATION
        if not advapi32.ConvertSecurityDescriptorToStringSecurityDescriptorW(
                descriptor, 1, 0x19, ctypes.byref(text), None):
            raise ctypes.WinError(ctypes.get_last_error())
        try:
            return ctypes.wstring_at(text)
        finally:
            kernel32.LocalFree(text)
    finally:
        kernel32.LocalFree(descriptor)


class Shell(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name) / 'work'
        self.root.mkdir()
        self.home = Path(temp.name)
        self.env = dict(os.environ, LOCALAPPDATA=str(self.home), HOME=str(self.home))
        self.server = mock.ThreadingHTTPServer(('127.0.0.1', 0), mock.Handler)
        self.server.ready = threading.Event()
        self.server.responses = []
        self.server.requests = []
        self.addCleanup(self.server.server_close)
        self.addCleanup(self.server.shutdown)
        threading.Thread(target=self.server.serve_forever, args=(0.02,), daemon=True).start()
        self.env.update(RCC_PROVIDER='openai', OPENAI_API_KEY=mock.KEY, OPENAI_MODEL='mock',
                        OPENAI_BASE_URL=f'http://127.0.0.1:{self.server.server_port}/v1')

    def command(self, *extra):
        return [str(mock.BIN), '-p', 'run', '--root', str(self.root), '--allow-shell', *extra]

    def approve(self, proc):
        log = b''
        while line := proc.stderr.readline():
            log += line
            match = re.match(rb'^Confirm (\d{6}) ', line)
            if match:
                proc.stdin.write(match[1] + b'\n')
                proc.stdin.flush()
                return match[1], log
        return None, log

    def run_approved(self, *commands, flags=()):
        self.server.responses = [(200, tools(*commands)), (200, mock.ANSWER)]
        with subprocess.Popen(self.command(*flags), env=self.env, stdin=subprocess.PIPE,
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE) as proc:
            timer = threading.Timer(15, proc.kill)
            timer.start()
            try:
                token, log = self.approve(proc)
                self.assertIsNotNone(token, log)
                mock.close_stdin(proc)
                out, err = proc.communicate(timeout=10)
                return proc.returncode, log + err, out
            finally:
                timer.cancel()
                if proc.poll() is None:
                    proc.kill()

    def test_explicit_flag_requires_root_and_excludes_file_modes(self):
        for cmd in [
            [str(mock.BIN), '-p', 'x', '--allow-shell'],
            self.command() + ['--allow-read', 'a.txt'],
            self.command() + ['--share-project'],
            self.command() + ['--allow-edit', 'a.txt'],
        ]:
            p = subprocess.run(cmd, env=self.env, capture_output=True, timeout=6)
            self.assertEqual(p.returncode, 2, cmd)
        self.assertFalse(self.server.requests)

    def test_schema_approval_and_result(self):
        self.server.responses = [
            (200, tools(frame('Shell', dict(command='echo hello')))),
            (200, mock.ANSWER),
        ]
        with subprocess.Popen(self.command(), env=self.env, stdin=subprocess.PIPE,
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE) as proc:
            timer = threading.Timer(10, proc.kill)
            timer.start()
            try:
                token, log = self.approve(proc)
                self.assertIsNotNone(token, log)
                self.assertIn(b'SHELL ', log)
                self.assertIn(b'$ echo hello', log)
                self.assertIn(b'timeout 10000 ms', log)
                mock.close_stdin(proc)
                out, err = proc.communicate(timeout=8)
                self.assertEqual(proc.returncode, 0, log + err)
                self.assertEqual(out, '蓝色\n'.encode())
            finally:
                timer.cancel()
                if proc.poll() is None:
                    proc.kill()
        first, second = self.server.requests
        exposed = first[2]['tools']
        self.assertEqual([t['function']['name'] for t in exposed], ['Shell'])
        params = exposed[0]['function']['parameters']
        self.assertEqual(params['required'], ['command'])
        self.assertEqual(params['properties']['timeout_ms']['minimum'], 100)
        self.assertEqual(params['properties']['timeout_ms']['maximum'], 60000)
        self.assertEqual(params['properties']['stdin']['type'], 'string')
        result = second[2]['messages'][-1]['content']
        self.assertIn('exit_code: 0', result)
        self.assertIn('hello', result)

    def test_stdin_is_piped_to_the_command(self):
        code, log, out = self.run_approved(frame('Shell', dict(command='sort', stdin='c\r\na\r\nb\r\n')))
        self.assertEqual(code, 0, log)
        self.assertIn(b'$ sort\n', log)
        self.assertIn(b'stdin c\\na\\nb\\n\n', log)
        self.assertIn(b'timeout 10000 ms', log)
        result = self.server.requests[1][2]['messages'][-1]['content']
        self.assertIn('exit_code: 0', result)
        stdout = result.split('stdout:')[1].split('stderr:')[0]
        self.assertEqual([line for line in stdout.splitlines() if line.strip()], ['a', 'b', 'c'])

    def test_stdin_is_refused_under_the_sandbox_before_approval(self):
        if sys.platform == 'darwin':
            self.skipTest('Shell sandbox is not supported on macOS')
        self.server.responses = [(200, tools(frame('Shell', dict(command='echo hi', stdin='x')))),
                                 (200, mock.ANSWER)]
        p = subprocess.run(self.command('--sandbox'), env=self.env, input=b'', capture_output=True, timeout=15)
        self.assertEqual(p.returncode, 0, p.stderr)
        self.assertNotIn(b'Confirm', p.stderr)
        self.assertNotIn(b'$ echo hi', p.stderr)
        result = self.server.requests[1][2]['messages'][-1]['content']
        self.assertEqual(result, 'Shell stdin is not supported under the sandbox')

    def test_declined_command_never_runs(self):
        self.server.responses = [
            (200, tools(frame('Shell', dict(command='echo ran> marker.txt')))),
            (200, mock.ANSWER),
        ]
        with subprocess.Popen(self.command(), env=self.env, stdin=subprocess.PIPE,
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE) as proc:
            timer = threading.Timer(10, proc.kill)
            timer.start()
            try:
                log = b''
                while line := proc.stderr.readline():
                    log += line
                    if re.match(rb'^Confirm \d{6} ', line):
                        break
                proc.stdin.write(b'no\n')
                proc.stdin.flush()
                mock.close_stdin(proc)
                out, err = proc.communicate(timeout=8)
                self.assertEqual(proc.returncode, 0, log + err)
                self.assertEqual(out, '蓝色\n'.encode())
            finally:
                timer.cancel()
                if proc.poll() is None:
                    proc.kill()
        self.assertFalse((self.root / 'marker.txt').exists())
        self.assertIn('Declined', self.server.requests[1][2]['messages'][-1]['content'])

    def test_repeated_denials_block_same_call_without_another_prompt(self):
        command = 'echo ran > marker.txt'
        self.server.responses = [
            (200, tools({**frame('Shell', dict(command=command)), 'id': f'm{i}'}))
            for i in range(4)
        ] + [(200, mock.ANSWER)]
        with subprocess.Popen(self.command(), env=self.env, stdin=subprocess.PIPE,
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE) as proc:
            timer = threading.Timer(15, proc.kill)
            timer.start()
            try:
                log = b''
                confirms = 0
                while line := proc.stderr.readline():
                    log += line
                    if re.match(rb'^Confirm \d{6} ', line):
                        confirms += 1
                        proc.stdin.write(b'no\n')
                        proc.stdin.flush()
                mock.close_stdin(proc)
                out, err = proc.communicate(timeout=8)
                self.assertEqual(proc.returncode, 0, log + err)
                self.assertEqual(out, '蓝色\n'.encode())
            finally:
                timer.cancel()
                if proc.poll() is None:
                    proc.kill()
        self.assertEqual(confirms, 3, log)
        self.assertFalse((self.root / 'marker.txt').exists())
        self.assertEqual(len(self.server.requests), 5)
        messages = self.server.requests[4][2]['messages']
        results = [m['content'] for m in messages if m['role'] == 'tool']
        self.assertEqual(results[:3], ['Declined'] * 3)
        self.assertIn('Tool denied: repeated attempts for Shell', results[3])
        self.assertIn('after 3 denials; stop retrying this call', results[3])

    def test_invalid_arguments_rejected_before_approval(self):
        for args in [dict(command=''), dict(command='   '), dict(command='x', timeout_ms=99),
                     dict(command='x', timeout_ms=60001), dict(command='x', extra=True),
                     dict(command='x\0y'),
                     dict(command='x', stdin='a\0b'), dict(command='x', stdin='x' * 16385)]:
            self.server.requests = []
            self.server.responses = [(200, tools(frame('Shell', args)))]
            with subprocess.Popen(self.command(), env=self.env, stdin=subprocess.PIPE,
                                  stdout=subprocess.PIPE, stderr=subprocess.PIPE) as proc:
                timer = threading.Timer(8, proc.kill)
                timer.start()
                try:
                    out, err = proc.communicate(timeout=6)
                finally:
                    timer.cancel()
                    if proc.poll() is None:
                        proc.kill()
            self.assertEqual(proc.returncode, 3, (args, out, err))
            self.assertNotIn(b'Confirm', err)
            self.assertEqual(len(self.server.requests), 1)

    def test_parallel_shell_with_other_tool_rejected(self):
        self.server.responses = [
            (200, tools(frame('Shell', dict(command='echo hi')),
                        frame('Read', dict(file_path='a.txt'), 1))),
            (200, mock.ANSWER),
        ]
        with subprocess.Popen(self.command(), env=self.env, stdin=subprocess.PIPE,
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE) as proc:
            timer = threading.Timer(10, proc.kill)
            timer.start()
            try:
                out, err = proc.communicate(input=b'', timeout=8)
                self.assertEqual(proc.returncode, 0, err)
            finally:
                timer.cancel()
                if proc.poll() is None:
                    proc.kill()
        self.assertNotIn(b'Confirm', err)
        messages = self.server.requests[1][2]['messages']
        results = [m['content'] for m in messages if m['role'] == 'tool']
        self.assertEqual(results, ['Submit Shell alone', 'Submit Shell alone'])

    def test_output_is_bounded(self):
        (self.root / 'big.py').write_text(
            "import sys\nsys.stdout.write('x'*70000)\nsys.stderr.write('y'*40000)\n")
        command = f'"{sys.executable}" big.py'
        code, log, _ = self.run_approved(frame('Shell', dict(command=command)))
        self.assertEqual(code, 0, log)
        result = self.server.requests[1][2]['messages'][-1]['content']
        self.assertIn('exit_code: 0', result)
        self.assertIn('[truncated: 32768/70000 bytes]', result)
        self.assertIn('[truncated: 32768/40000 bytes]', result)
        self.assertLess(len(result), 70_000)

    def test_combined_output_over_limit_fails_and_kills_tree(self):
        (self.root / 'flood.py').write_text(
            "import os, subprocess, sys, time\n"
            "child = subprocess.Popen([sys.executable, '-c', 'import time; time.sleep(30)'])\n"
            "with open('pids.txt', 'w') as f:\n"
            "    f.write(f'{os.getpid()} {child.pid}')\n"
            "chunk = 'x' * 65536\n"
            "try:\n"
            "    for _ in range(34):\n"
            "        sys.stdout.write(chunk); sys.stdout.flush()\n"
            "        sys.stderr.write(chunk); sys.stderr.flush()\n"
            "except (BrokenPipeError, OSError):\n"
            "    pass\n"
            "time.sleep(30)\n")
        command = f'"{sys.executable}" flood.py'
        code, log, _ = self.run_approved(
            frame('Shell', dict(command=command, timeout_ms=3000)))
        self.assertEqual(code, 0, log)
        pids = self.wait_pids()
        self.wait_dead(pids)
        result = self.server.requests[1][2]['messages'][-1]['content']
        self.assertIn('exceeded 4 MiB', result)
        self.assertIn('process tree terminated', result)
        self.assertNotIn('exit_code:', result)

    def test_output_at_combined_limit_succeeds(self):
        (self.root / 'exact.py').write_text(
            "import sys\n"
            "chunk = 'x' * 1048576\n"
            "for _ in range(2):\n"
            "    sys.stdout.write(chunk); sys.stdout.flush()\n"
            "    sys.stderr.write(chunk); sys.stderr.flush()\n")
        command = f'"{sys.executable}" exact.py'
        code, log, _ = self.run_approved(frame('Shell', dict(command=command)))
        self.assertEqual(code, 0, log)
        result = self.server.requests[-1][2]['messages'][-1]['content']
        self.assertIn('exit_code: 0', result)
        self.assertEqual(result.count('[truncated: 32768/2097152 bytes]'), 2, result[-300:])

    def test_output_over_limit_fails_after_a_quick_exit(self):
        (self.root / 'spit.py').write_text(
            "import sys\nsys.stdout.write('x' * (4 * 1024 * 1024 + 1))\nsys.stdout.flush()\n")
        command = f'"{sys.executable}" spit.py'
        code, log, _ = self.run_approved(frame('Shell', dict(command=command)))
        self.assertEqual(code, 0, log)
        result = self.server.requests[-1][2]['messages'][-1]['content']
        self.assertIn('exceeded 4 MiB', result)
        self.assertNotIn('exit_code:', result)

    def write_spawner(self):
        (self.root / 'spawn.py').write_text(
            "import os, subprocess, sys, time\n"
            "child = subprocess.Popen([sys.executable, '-c', 'import time; time.sleep(30)'])\n"
            "with open('pids.txt', 'w') as f:\n"
            "    f.write(f'{os.getpid()} {child.pid}')\n"
            "while True:\n"
            "    print('spam', flush=True)\n"
            "    time.sleep(0.05)\n")

    def wait_pids(self):
        pids_file = self.root / 'pids.txt'
        for _ in range(100):
            if pids_file.exists() and pids_file.read_text().strip():
                return [int(x) for x in pids_file.read_text().split()]
            time.sleep(0.05)
        self.fail('spawner did not write pids')

    def wait_dead(self, pids):
        for _ in range(100):
            if not any(alive(pid) for pid in pids):
                return
            time.sleep(0.05)
        self.fail(f'processes still alive: {[pid for pid in pids if alive(pid)]}')

    def test_timeout_kills_process_tree(self):
        self.write_spawner()
        command = f'"{sys.executable}" spawn.py'
        self.server.responses = [
            (200, tools(frame('Shell', dict(command=command, timeout_ms=600)))),
            (200, mock.ANSWER),
        ]
        with subprocess.Popen(self.command(), env=self.env, stdin=subprocess.PIPE,
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE) as proc:
            timer = threading.Timer(15, proc.kill)
            timer.start()
            try:
                token, log = self.approve(proc)
                self.assertIsNotNone(token, log)
                pids = self.wait_pids()
                mock.close_stdin(proc)
                out, err = proc.communicate(timeout=10)
                self.assertEqual(proc.returncode, 0, log + err)
            finally:
                timer.cancel()
                if proc.poll() is None:
                    proc.kill()
        self.wait_dead(pids)
        result = self.server.requests[1][2]['messages'][-1]['content']
        self.assertIn('timed out after 600 ms', result)
        self.assertIn('process tree terminated', result)

    @unittest.skipUnless(mock.WIN, 'console windows are a Windows behaviour')
    def test_background_children_never_open_a_console_window(self):
        """A host that runs rcc without a console must not get one window per command.

        `cmd` and the cleanup `taskkill` are background children: created without
        CREATE_NO_WINDOW each of them allocates a console of its own, and Windows shows
        that console as a window for about a tenth of a second. The timeout covers both.
        """
        rules = self.root / 'rules.json'
        rules.write_text(json.dumps({'rules': [
            {'tool': 'Shell', 'match': 'ping*', 'decision': 'allow'}]}), encoding='utf-8')
        self.server.responses = [
            (200, tools(frame('Shell', dict(command='ping -n 20 127.0.0.1', timeout_ms=300)))),
            (200, mock.ANSWER),
        ]
        with mock.ConsoleWatch() as watch:
            p = subprocess.run(self.command('--rules', str(rules)), env=self.env, input=b'',
                               capture_output=True, timeout=20,
                               creationflags=mock.DETACHED_PROCESS)
        self.assertEqual(p.returncode, 0, p.stderr)
        self.assertEqual(watch.appeared, [])

    def test_cancel_kills_process_tree(self):
        if mock.WIN and '--isolated' not in sys.argv:
            # Never deliver a console signal to the developer's terminal, and never show a
            # window while getting a console of the test's own.
            with mock.ConsoleWatch() as watch:
                child = mock.run_isolated(Path(__file__), self._testMethodName, 35)
            self.assertEqual((watch.appeared, child.returncode), ([], 0),
                             child.stderr.decode(errors='replace'))
            return
        if mock.WIN:
            self.assertTrue(ctypes.windll.kernel32.SetConsoleCtrlHandler(None, False))
        self.write_spawner()
        command = f'"{sys.executable}" spawn.py'
        self.server.responses = [(200, tools(frame('Shell', dict(command=command))))]
        with subprocess.Popen(self.command(), env=self.env, stdin=subprocess.PIPE,
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE) as proc:
            timer = threading.Timer(15, proc.kill)
            timer.start()
            try:
                token, log = self.approve(proc)
                self.assertIsNotNone(token, log)
                pids = self.wait_pids()
                if mock.WIN:
                    ids = (ctypes.c_uint * 8)()
                    count = ctypes.windll.kernel32.GetConsoleProcessList(ids, 8)
                    self.assertGreater(count, 0)
                    listed = set(ids[:count])
                    self.assertIn(os.getpid(), listed)
                    self.assertIn(proc.pid, listed)
                    signal.signal(signal.SIGINT, signal.SIG_IGN)
                    self.assertTrue(ctypes.windll.kernel32.GenerateConsoleCtrlEvent(0, 0))
                else:
                    proc.send_signal(signal.SIGINT)
                mock.close_stdin(proc)
                out, err = proc.communicate(timeout=10)
                self.assertEqual(proc.returncode, 130, log + err)
                self.assertEqual(out, b'')
            finally:
                timer.cancel()
                if proc.poll() is None:
                    proc.kill()
        self.wait_dead(pids)
        self.assertEqual(len(self.server.requests), 1)

    def test_sandbox_flag_contract(self):
        cases = [
            [str(mock.BIN), '-p', 'x', '--root', str(self.root), '--sandbox'],
            self.command('--sandbox') + ['--allow-read', 'a.txt'],
        ]
        for cmd in cases:
            p = subprocess.run(cmd, env=self.env, capture_output=True, timeout=6)
            self.assertEqual(p.returncode, 2, cmd)
        self.assertFalse(self.server.requests)

    def test_sandbox_preview_and_platform_enforcement(self):
        if sys.platform == 'darwin':
            p = subprocess.run(self.command('--sandbox'), env=self.env,
                               capture_output=True, timeout=6)
            self.assertEqual(p.returncode, 2, p.stderr)
            self.assertIn(b'Shell sandbox is not supported', p.stderr)
            self.assertFalse(self.server.requests)
            return
        if sys.platform.startswith('linux'):
            expected = 'landlock'
        else:
            expected = 'job-object+low-integrity'
        # Both sandboxes deny the system temp directory, so the command's temp directory
        # is redirected into the root; the comparison is on resolved paths because rcc
        # canonicalizes the root.
        script = ("import tempfile\n"
                  "from pathlib import Path\n"
                  "Path('inside.txt').write_text('ok')\n"
                  "try:\n"
                  "    Path('../outside.txt').write_text('bad')\n"
                  "    print('outside=written')\n"
                  "except PermissionError:\n"
                  "    print('outside=blocked')\n"
                  "print('inside=ok')\n"
                  "expected = Path.cwd().resolve() / '.rcc-sandbox-tmp'\n"
                  "print('tmp_in_root=' + str(Path(tempfile.gettempdir()).resolve() == expected))\n"
                  "Path(tempfile.gettempdir(), 'scratch.txt').write_text('ok')\n"
                  "print('tmp_writable=ok')\n")
        (self.root / 'sandbox_check.py').write_text(script)
        command = f'"{sys.executable}" sandbox_check.py'
        self.server.responses = [
            (200, tools(frame('Shell', dict(command=command)))),
            (200, mock.ANSWER),
        ]
        with subprocess.Popen(self.command('--sandbox'), env=self.env,
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                              stderr=subprocess.PIPE) as proc:
            timer = threading.Timer(15, proc.kill)
            timer.start()
            try:
                token, log = self.approve(proc)
                self.assertIsNotNone(token, log)
                self.assertIn(f'sandbox: {expected}'.encode(), log)
                mock.close_stdin(proc)
                out, err = proc.communicate(timeout=10)
                self.assertEqual(proc.returncode, 0, log + err)
                self.assertEqual(out, '蓝色\n'.encode())
            finally:
                timer.cancel()
                if proc.poll() is None:
                    proc.kill()
        result = self.server.requests[1][2]['messages'][-1]['content']
        self.assertIn(f'sandbox: {expected}', result)
        self.assertIn('inside=ok', result)
        self.assertTrue((self.root / 'inside.txt').exists())
        self.assertIn('outside=blocked', result)
        self.assertFalse((self.home / 'outside.txt').exists())
        self.assertIn('tmp_in_root=True', result)
        self.assertIn('tmp_writable=ok', result)
        self.assertFalse((self.root / '.rcc-sandbox-tmp').exists(), 'temp removed with the registry')

    @unittest.skipUnless(mock.WIN, 'Windows Low integrity write isolation')
    def test_sandbox_low_integrity_temp_and_label_restore(self):
        self.assertEqual(label_sddl(self.root), '')
        (self.root / 'sandbox_temp.py').write_text(
            "import os\n"
            "from pathlib import Path\n"
            "print('temp=' + os.environ['TEMP'])\n"
            "Path(os.environ['TEMP'], 'scratch.txt').write_text('ok')\n"
            "print('scratch=' + Path(os.environ['TEMP'], 'scratch.txt').read_text())\n")
        command = f'"{sys.executable}" sandbox_temp.py'
        temp = self.root / '.rcc-sandbox-tmp'
        # A fresh root comes back unlabelled, without the temp directory.
        code, log, _ = self.run_approved(frame('Shell', dict(command=command)), flags=('--sandbox',))
        self.assertEqual(code, 0, log)
        result = self.server.requests[1][2]['messages'][-1]['content']
        self.assertIn(f'temp={temp}', result)
        self.assertIn('scratch=ok', result)
        self.assertNotIn('(ML;', label_sddl(self.root))
        self.assertFalse(temp.exists(), 'temporary directory removed with the registry')

        # A root the user labelled beforehand gets that exact label back; a temp directory
        # left by a killed session is reused and then removed.
        subprocess.run(['icacls', str(self.root), '/setintegritylevel', 'M'],
                       capture_output=True, timeout=6, check=True)
        before = label_sddl(self.root)
        self.assertIn('(ML;', before)
        temp.mkdir()
        (temp / 'stale.txt').write_text('leftover')
        code, log, _ = self.run_approved(frame('Shell', dict(command=command)), flags=('--sandbox',))
        self.assertEqual(code, 0, log)
        result = self.server.requests[3][2]['messages'][-1]['content']
        self.assertIn('scratch=ok', result)
        self.assertEqual(label_sddl(self.root), before)
        self.assertFalse(temp.exists())

    @unittest.skipUnless(mock.WIN, 'Windows Job Object memory limit')
    def test_sandbox_job_memory_limit(self):
        (self.root / 'memory_bomb.py').write_text(
            "b = bytearray(640 * 1024 * 1024)\nprint(len(b))\n")
        command = f'"{sys.executable}" memory_bomb.py'
        code, log, _ = self.run_approved(frame('Shell', dict(command=command)),
                                         flags=('--sandbox',))
        self.assertEqual(code, 0, log)
        result = self.server.requests[1][2]['messages'][-1]['content']
        self.assertIn('sandbox: job-object+low-integrity', result)
        self.assertIn('exit_code: 1', result)
        self.assertIn('MemoryError', result)

    @unittest.skipUnless(mock.WIN, 'Windows console code pages')
    def test_console_code_page_output_is_decoded(self):
        # cmd and native tools print in the console output code page, not UTF-8; on a 936
        # system those bytes must not be lost to replacement characters.
        (self.root / 'emit_gbk.py').write_bytes(
            "import sys\nsys.stdout.buffer.write('拒绝访问'.encode('gbk'))\n".encode('utf-8'))
        command = f'"{sys.executable}" emit_gbk.py'
        code, log, _ = self.run_approved(frame('Shell', dict(command=command)))
        self.assertEqual(code, 0, log)
        result = self.server.requests[-1][2]['messages'][-1]['content']
        kernel32 = ctypes.windll.kernel32
        console_page = kernel32.GetConsoleOutputCP() or kernel32.GetOEMCP()
        if kernel32.GetOEMCP() == 936:
            self.assertIn('拒绝访问', result)
            self.assertNotIn('\ufffd', result)
            self.assertNotIn('decoded as Windows code page', result)
        elif console_page not in (932, 949, 950):
            # A single-byte console code page maps every byte: rcc reports that the text is a guess.
            self.assertIn('[not UTF-8: decoded as Windows code page ', result)
            self.assertNotIn('拒绝访问', result)
        # Other double-byte systems decode the bytes or refuse them; either way the command ran.
        self.assertIn('exit_code: 0', result)

    def test_truncated_utf8_output_stays_utf8(self):
        # 65 KB of UTF-8 Chinese is cut at the 32 KiB limit inside a character. That is
        # still UTF-8: the text stays Chinese instead of being decoded as a code page.
        (self.root / 'emit_big.py').write_bytes(
            "import sys\nsys.stdout.buffer.write(('中文输出\\n' * 5000).encode('utf-8'))\n"
            .encode('utf-8'))
        command = f'"{sys.executable}" emit_big.py'
        code, log, _ = self.run_approved(frame('Shell', dict(command=command)))
        self.assertEqual(code, 0, log)
        result = self.server.requests[-1][2]['messages'][-1]['content']
        self.assertIn('[truncated: 32768/65000 bytes]', result)
        self.assertIn('中文输出\n中文输出\n中文\ufffd', result)
        self.assertNotIn('decoded as Windows code page', result)

    @unittest.skipUnless(mock.WIN, 'Windows console code pages')
    def test_truncated_code_page_output_keeps_its_text(self):
        # GBK output cut at the 32 KiB limit inside a two-byte character keeps everything
        # before the cut instead of losing the whole stream to replacement characters.
        if ctypes.windll.kernel32.GetOEMCP() != 936:
            self.skipTest('needs a 936 (Chinese) OEM code page')
        (self.root / 'emit_big_gbk.py').write_bytes(
            "import sys\nsys.stdout.buffer.write(('ab中\\n' * 8000).encode('gbk'))\n".encode('utf-8'))
        command = f'"{sys.executable}" emit_big_gbk.py'
        code, log, _ = self.run_approved(frame('Shell', dict(command=command)))
        self.assertEqual(code, 0, log)
        result = self.server.requests[-1][2]['messages'][-1]['content']
        self.assertIn('[truncated: 32768/40000 bytes]', result)
        self.assertIn('ab中\nab中\nab\ufffd', result)
        self.assertEqual(result.count('\ufffd'), 1, result[-120:])

    def test_sandbox_timeout_kills_process_tree(self):
        if sys.platform == 'darwin':
            self.skipTest('Shell sandbox is not supported on macOS')
        self.write_spawner()
        command = f'"{sys.executable}" spawn.py'
        self.server.responses = [
            (200, tools(frame('Shell', dict(command=command, timeout_ms=600)))),
            (200, mock.ANSWER),
        ]
        with subprocess.Popen(self.command('--sandbox'), env=self.env,
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                              stderr=subprocess.PIPE) as proc:
            timer = threading.Timer(15, proc.kill)
            timer.start()
            try:
                token, log = self.approve(proc)
                self.assertIsNotNone(token, log)
                pids = self.wait_pids()
                mock.close_stdin(proc)
                out, err = proc.communicate(timeout=10)
                self.assertEqual(proc.returncode, 0, log + err)
            finally:
                timer.cancel()
                if proc.poll() is None:
                    proc.kill()
        self.wait_dead(pids)
        result = self.server.requests[1][2]['messages'][-1]['content']
        self.assertIn('timed out after 600 ms', result)
        self.assertIn('process tree terminated', result)


if __name__ == '__main__':
    unittest.main(argv=[sys.argv[0], 'Shell.' + sys.argv[-1]] if '--isolated' in sys.argv else None)
