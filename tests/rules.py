"""Permission rule file v0: target-scoped allow/deny, approval bypass and config errors."""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import threading
import unittest

import network as mock


def frame(name, args, index=0):
    return dict(index=index, id=f'm{index}', type='function',
                function=dict(name=name, arguments=json.dumps(args)))


def tools(*calls):
    return mock.event(dict(tool_calls=list(calls)), 'tool_calls') + mock.DONE


class Rules(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.dir = Path(temp.name)
        self.root = self.dir / 'work'
        self.root.mkdir()
        self.home = self.dir
        self.env = dict(os.environ, LOCALAPPDATA=str(self.home), HOME=str(self.home))
        self.server = mock.ThreadingHTTPServer(('127.0.0.1', 0), mock.Handler)
        self.server.ready = threading.Event()
        self.server.responses = []
        self.server.requests = []
        self.addCleanup(self.server.server_close)
        self.addCleanup(self.server.shutdown)
        threading.Thread(target=self.server.serve_forever, args=(0.02,), daemon=True).start()
        self.env.update(
            RCC_PROVIDER='openai',
            OPENAI_API_KEY=mock.KEY,
            OPENAI_MODEL='mock',
            OPENAI_BASE_URL=f'http://127.0.0.1:{self.server.server_port}/v1',
        )

    def rules(self, entries):
        path = self.dir / 'rules.json'
        path.write_text(json.dumps({'rules': entries}), encoding='utf-8')
        return str(path)

    def run_plain(self, *flags):
        command = [str(mock.BIN), '-p', 'run', *flags]
        return subprocess.run(
            command, env=self.env, input=b'', capture_output=True, timeout=15
        )

    def tool_results(self, request):
        return [
            m['content']
            for m in request[2]['messages']
            if m['role'] == 'tool'
        ]

    def test_shell_allow_skips_confirmation_and_deny_blocks_execution(self):
        rules = self.rules([
            {'tool': 'Shell', 'match': 'echo allowed*', 'decision': 'allow'},
            {'tool': 'Shell', 'match': 'echo denied*', 'decision': 'deny'},
        ])
        self.server.responses = [
            (200, tools(frame('Shell', dict(command='echo allowed')))),
            (200, tools(frame('Shell', dict(command='echo denied > marker.txt')))),
            (200, mock.ANSWER),
        ]
        proc = self.run_plain(
            '--root', str(self.root), '--allow-shell', '--rules', rules
        )
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertNotIn(b'Confirm', proc.stderr)
        self.assertIn(b'SHELL ', proc.stderr)
        self.assertFalse((self.root / 'marker.txt').exists())
        results = self.tool_results(self.server.requests[-1])
        self.assertEqual(len(results), 2)
        self.assertIn('exit_code: 0', results[0])
        self.assertIn('allowed', results[0])
        self.assertEqual(results[1], 'Tool denied')

    def test_read_deny_rule_blocks_matching_path(self):
        (self.root / 'ok.txt').write_text('hello', encoding='utf-8')
        (self.root / 'secret.txt').write_text('hidden', encoding='utf-8')
        rules = self.rules([
            {'tool': 'Read', 'match': 'secret.txt', 'decision': 'deny'},
        ])
        self.server.responses = [
            (200, tools(frame('Read', dict(file_path='secret.txt')))),
            (200, tools(frame('Read', dict(file_path='ok.txt')))),
            (200, mock.ANSWER),
        ]
        proc = self.run_plain(
            '--root', str(self.root), '--share-project', '--rules', rules
        )
        self.assertEqual(proc.returncode, 0, proc.stderr)
        results = self.tool_results(self.server.requests[-1])
        self.assertEqual(results, ['Tool denied', 'hello'])

    def test_edit_allow_skips_confirmation(self):
        path = self.root / 'a.txt'
        path.write_text('before', encoding='utf-8')
        rules = self.rules([
            {'tool': 'Edit', 'match': 'a.txt', 'decision': 'allow'},
        ])
        self.server.responses = [
            (200, tools(frame('Read', dict(file_path='a.txt')))),
            (200, tools(frame('Edit', dict(
                file_path='a.txt', old_string='before', new_string='after',
                replace_all=False)))),
            (200, mock.ANSWER),
        ]
        proc = self.run_plain(
            '--root', str(self.root), '--allow-edit', 'a.txt', '--rules', rules
        )
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertNotIn(b'Confirm', proc.stderr)
        self.assertEqual(path.read_text(encoding='utf-8'), 'after')
        self.assertEqual(self.tool_results(self.server.requests[-1])[-1], 'Applied')

    def test_glob_grep_rules_filter_actual_files(self):
        (self.root / 'secret').mkdir()
        (self.root / 'ok.txt').write_text('needle\n', encoding='utf-8')
        (self.root / 'secret' / 'a.txt').write_text('needle\n', encoding='utf-8')
        rules = self.rules([
            {'tool': 'Glob', 'match': 'secret/**', 'decision': 'deny'},
            {'tool': 'Grep', 'match': 'secret/**', 'decision': 'deny'},
        ])
        self.server.responses = [
            (200, tools(frame('Glob', dict(pattern='**/*')))),
            (200, tools(frame('Grep', dict(pattern='needle')))),
            (200, mock.ANSWER),
        ]
        proc = self.run_plain(
            '--root', str(self.root), '--share-project', '--rules', rules
        )
        self.assertEqual(proc.returncode, 0, proc.stderr)
        results = self.tool_results(self.server.requests[-1])
        self.assertEqual(len(results), 2)
        self.assertIn('ok.txt', results[0])
        self.assertNotIn('secret', results[0])
        self.assertIn('ok.txt:1:needle', results[1])
        self.assertNotIn('secret', results[1])

    def test_read_deny_rule_filters_glob_grep_candidates(self):
        (self.root / 'secret').mkdir()
        (self.root / 'ok.txt').write_text('needle\n', encoding='utf-8')
        (self.root / 'other.txt').write_text('needle\n', encoding='utf-8')
        (self.root / 'secret' / 'a.txt').write_text('needle\n', encoding='utf-8')
        rules = self.rules([
            {'tool': 'Read', 'match': 'secret/**', 'decision': 'deny'},
            {'tool': 'Read', 'match': 'ok.txt', 'decision': 'allow'},
        ])
        self.server.responses = [
            (200, tools(frame('Glob', dict(pattern='**/*')))),
            (200, tools(frame('Grep', dict(pattern='needle')))),
            (200, mock.ANSWER),
        ]
        proc = self.run_plain(
            '--root', str(self.root), '--share-project', '--rules', rules
        )
        self.assertEqual(proc.returncode, 0, proc.stderr)
        results = self.tool_results(self.server.requests[-1])
        self.assertEqual(len(results), 2)
        for result in results:
            self.assertNotIn('secret', result)
        self.assertIn('ok.txt', results[0])
        self.assertIn('other.txt', results[0])
        self.assertIn('other.txt:1:needle', results[1])

    def test_user_rules_auto_load_and_invalid_fails_before_network(self):
        (self.root / 'ok.txt').write_text('hello', encoding='utf-8')
        (self.root / 'secret.txt').write_text('hidden', encoding='utf-8')
        state = self.home / '.rcc'
        state.mkdir()
        user_rules = state / 'rules.json'
        user_rules.write_text(json.dumps({'rules': [
            {'tool': 'Read', 'match': 'secret.txt', 'decision': 'deny'},
        ]}), encoding='utf-8')
        self.server.responses = [
            (200, tools(frame('Read', dict(file_path='secret.txt')))),
            (200, tools(frame('Read', dict(file_path='ok.txt')))),
            (200, mock.ANSWER),
        ]
        proc = self.run_plain('--root', str(self.root), '--share-project')
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertEqual(self.tool_results(self.server.requests[-1]), ['Tool denied', 'hello'])

        self.server.requests.clear()
        user_rules.write_text('{', encoding='utf-8')
        proc = self.run_plain('--root', str(self.root), '--share-project')
        self.assertEqual(proc.returncode, 2, proc.stderr)
        self.assertIn(b'Invalid rules file', proc.stderr)
        self.assertFalse(self.server.requests)

    def test_user_rules_disable_switch(self):
        (self.root / 'secret.txt').write_text('hidden', encoding='utf-8')
        state = self.home / '.rcc'
        state.mkdir()
        user_rules = state / 'rules.json'
        user_rules.write_text(json.dumps({'rules': [
            {'tool': 'Read', 'match': 'secret.txt', 'decision': 'deny'},
        ]}), encoding='utf-8')
        self.env['RCC_NO_USER_RULES'] = '1'
        self.server.responses = [
            (200, tools(frame('Read', dict(file_path='secret.txt')))),
            (200, mock.ANSWER),
        ]
        proc = self.run_plain('--root', str(self.root), '--share-project')
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertEqual(self.tool_results(self.server.requests[-1]), ['hidden'])

        user_rules.write_text('{', encoding='utf-8')
        self.server.requests.clear()
        self.server.responses = [(200, mock.ANSWER)]
        proc = self.run_plain('--root', str(self.root), '--share-project')
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertEqual(len(self.server.requests), 1)

        self.env['RCC_NO_USER_RULES'] = '2'
        self.server.requests.clear()
        proc = self.run_plain('--root', str(self.root), '--share-project')
        self.assertEqual(proc.returncode, 2, proc.stderr)
        self.assertIn(b'RCC_NO_USER_RULES must be 0 or 1', proc.stderr)
        self.assertFalse(self.server.requests)

    def test_rules_audit_logs_decisions_and_rejects_invalid_path(self):
        (self.root / 'ok.txt').write_text('hello', encoding='utf-8')
        (self.root / 'secret.txt').write_text('hidden', encoding='utf-8')
        rules = self.rules([
            {'tool': 'Read', 'match': 'secret.txt', 'decision': 'deny'},
        ])
        audit = self.dir / 'audit.jsonl'
        self.server.responses = [
            (200, tools(frame('Read', dict(file_path='secret.txt')))),
            (200, tools(frame('Read', dict(file_path='ok.txt')))),
            (200, mock.ANSWER),
        ]
        proc = self.run_plain(
            '--root', str(self.root), '--share-project',
            '--rules', rules, '--rules-audit', str(audit),
        )
        self.assertEqual(proc.returncode, 0, proc.stderr)
        records = [json.loads(line) for line in audit.read_text(encoding='utf-8').splitlines()]
        self.assertEqual(len(records), 4)
        self.assertEqual([r['phase'] for r in records], ['precheck', 'result', 'precheck', 'result'])
        self.assertEqual(records[0]['tool'], 'Read')
        self.assertEqual(records[0]['target'], 'secret.txt')
        self.assertEqual(records[0]['base'], 'allow')
        self.assertEqual(records[0]['decision'], 'deny')
        self.assertFalse(records[0]['repeated_denial'])
        self.assertEqual(records[0]['rule_source'], 'cli')
        self.assertEqual(records[0]['rule_match'], 'secret.txt')
        self.assertEqual(records[1]['tool'], 'Read')
        self.assertEqual(records[1]['target'], 'secret.txt')
        self.assertNotIn('reason', records[0])
        self.assertEqual(records[1]['status'], 'denied')
        self.assertEqual(records[1]['approval'], 'none')
        self.assertEqual(records[1]['reason'], 'rule_deny')
        self.assertNotIn('message', records[1])
        self.assertEqual(records[2]['target'], 'ok.txt')
        self.assertNotIn('reason', records[2])
        self.assertEqual(records[2]['decision'], 'allow')
        self.assertEqual(records[2]['rule_source'], 'base')
        self.assertIsNone(records[2]['rule_match'])
        self.assertEqual(records[3]['target'], 'ok.txt')
        self.assertEqual(records[3]['status'], 'ok')
        self.assertEqual(records[3]['approval'], 'auto')
        self.assertNotIn('content', records[3])
        self.assertNotIn('reason', records[3])

        self.server.requests.clear()
        proc = self.run_plain(
            '--root', str(self.root), '--share-project',
            '--rules-audit', str(self.root),
        )
        self.assertEqual(proc.returncode, 2, proc.stderr)
        self.assertIn(b'Invalid rules audit file', proc.stderr)
        self.assertFalse(self.server.requests)
        proc = self.run_plain(
            '--root', str(self.root), '--share-project',
            '--rules-audit', str(audit), '--rules-audit', str(audit),
        )
        self.assertEqual(proc.returncode, 2, proc.stderr)
        self.assertFalse(self.server.requests)

    def test_rules_audit_enumerates_all_matching_rules(self):
        (self.root / 'ok.txt').write_text('hello', encoding='utf-8')
        user_state = self.home / '.rcc'
        user_state.mkdir()
        (user_state / 'rules.json').write_text(json.dumps({'rules': [
            {'tool': 'Shell', 'match': 'echo *', 'decision': 'allow'},
        ]}), encoding='utf-8')
        project_state = self.root / '.rcc'
        project_state.mkdir()
        (project_state / 'rules.json').write_text(json.dumps({'rules': [
            {'tool': 'Shell', 'match': 'echo *', 'decision': 'allow'},
        ]}), encoding='utf-8')
        rules = self.rules([
            {'tool': 'Shell', 'match': 'echo multi', 'decision': 'allow'},
            {'tool': 'Glob', 'match': '*', 'decision': 'deny'},
        ])
        audit = self.dir / 'all-hits-audit.jsonl'
        self.server.responses = [
            (200, tools(frame('Shell', dict(command='echo multi')))),
            (200, mock.ANSWER),
        ]
        proc = self.run_plain(
            '--root', str(self.root), '--allow-shell',
            '--rules', rules, '--trust-rules', str(self.root),
            '--rules-audit', str(audit),
        )
        self.assertEqual(proc.returncode, 0, proc.stderr)
        records = [
            json.loads(line) for line in audit.read_text(encoding='utf-8').splitlines()
        ]
        self.assertEqual([r['phase'] for r in records], ['precheck', 'result'])
        shell = records[0]
        self.assertEqual(shell['base'], 'ask')
        self.assertEqual(shell['decision'], 'allow')
        self.assertEqual(shell['rule_source'], 'user')
        self.assertEqual(shell['rule_match'], 'echo *')
        self.assertEqual(shell['rule_matches'], [
            {'source': 'user', 'decision': 'allow', 'match': 'echo *'},
            {'source': 'cli', 'decision': 'allow', 'match': 'echo multi'},
            {'source': 'project', 'decision': 'allow', 'match': 'echo *'},
        ])
        self.assertIn('multi', self.tool_results(self.server.requests[-1])[0])
        self.assertNotIn('rule_matches', records[1])

        base_audit = self.dir / 'base-audit.jsonl'
        self.server.requests.clear()
        self.server.responses = [
            (200, tools(frame('Read', dict(file_path='ok.txt')))),
            (200, tools(frame('Glob', dict(pattern='*')))),
            (200, mock.ANSWER),
        ]
        proc = self.run_plain(
            '--root', str(self.root), '--share-project',
            '--rules', rules, '--trust-rules', str(self.root),
            '--rules-audit', str(base_audit),
        )
        self.assertEqual(proc.returncode, 0, proc.stderr)
        base_records = [
            json.loads(line) for line in base_audit.read_text(encoding='utf-8').splitlines()
        ]
        self.assertEqual([r['phase'] for r in base_records], ['precheck', 'result'] * 2)
        read = base_records[0]
        self.assertEqual(read['rule_source'], 'base')
        self.assertIsNone(read['rule_match'])
        self.assertEqual(read['rule_matches'], [])
        glob = base_records[2]
        self.assertEqual(glob['tool'], 'Glob')
        # Glob rules filter candidate paths during search, never the call itself.
        self.assertEqual(glob['decision'], 'allow')
        self.assertEqual(glob['rule_source'], 'base')
        self.assertEqual(glob['rule_matches'], [])
        for result in (base_records[1], base_records[3]):
            self.assertNotIn('rule_matches', result)

    def test_rules_audit_records_confirm_approval(self):
        rules = self.rules([
            {'tool': 'Shell', 'match': 'echo ask*', 'decision': 'ask'},
        ])
        audit = self.dir / 'ask-audit.jsonl'
        self.server.responses = [
            (200, tools(frame('Shell', dict(command='echo ask')))),
            (200, mock.ANSWER),
        ]
        proc = self.run_plain(
            '--root', str(self.root), '--allow-shell',
            '--rules', rules, '--rules-audit', str(audit),
        )
        self.assertEqual(proc.returncode, 0, proc.stderr)
        records = [json.loads(line) for line in audit.read_text(encoding='utf-8').splitlines()]
        self.assertEqual([r['phase'] for r in records], ['precheck', 'result'])
        self.assertEqual(records[0]['decision'], 'ask')
        self.assertEqual(records[0]['rule_source'], 'cli')
        self.assertEqual(records[0]['rule_match'], 'echo ask*')
        self.assertEqual(records[1]['status'], 'declined')
        self.assertEqual(records[1]['approval'], 'confirm')
        self.assertEqual(self.tool_results(self.server.requests[-1]), ['Declined'])

    def test_remembered_approval_is_exact_and_scoped_to_one_question(self):
        rules = self.rules([
            {'tool': 'Shell', 'match': 'echo ask*', 'decision': 'ask'},
        ])
        audit = self.dir / 'remembered-audit.jsonl'
        commands = ['echo ask', 'echo ask', 'echo ask other', 'echo ask other', 'echo ask']
        self.server.responses = [
            (200, tools(frame('Shell', dict(command=command)))) for command in commands
        ] + [(200, mock.ANSWER)]
        command = [
            str(mock.BIN), '-p', 'run', '--root', str(self.root), '--allow-shell',
            '--rules', rules, '--rules-audit', str(audit),
        ]
        with subprocess.Popen(
            command, env=self.env, stdin=subprocess.PIPE,
            stdout=subprocess.PIPE, stderr=subprocess.PIPE,
        ) as proc:
            timer = threading.Timer(15, proc.kill)
            timer.start()
            log = b''
            prompts = []

            def answer(suffix):
                nonlocal log
                while line := proc.stderr.readline():
                    log += line
                    if line.startswith(b'Confirm '):
                        token = line.split()[1]
                        proc.stdin.write(token + suffix)
                        proc.stdin.flush()
                        prompts.append(token)
                        return True
                return False

            try:
                # First call: Always. Second identical call: must not prompt.
                self.assertTrue(answer(b'!\n'), log)
                # A different command shares the rule but not the remembered call.
                self.assertTrue(answer(b'\n'), log)
                # Once was not remembered, so the same different command prompts again.
                self.assertTrue(answer(b'\n'), log)
                mock.close_stdin(proc)
                out, err = proc.communicate(timeout=10)
                self.assertEqual(proc.returncode, 0, log + err)
            finally:
                timer.cancel()
                if proc.poll() is None:
                    proc.kill()
        self.assertEqual(len(prompts), 3, log + err)
        self.assertEqual((log + err).count(b'Confirm '), 3, log + err)
        results = self.tool_results(self.server.requests[-1])
        self.assertEqual(len(results), 5)
        self.assertTrue(all('exit_code: 0' in result for result in results), results)
        self.assertIn('ask other', results[2])
        records = [
            json.loads(line) for line in audit.read_text(encoding='utf-8').splitlines()
        ]
        self.assertEqual(len(records), 10)
        self.assertEqual([r['phase'] for r in records], ['precheck', 'result'] * 5)
        self.assertTrue(all(r['decision'] == 'ask' for r in records[::2]))
        self.assertTrue(all(r['status'] == 'ok' for r in records[1::2]))
        self.assertEqual(
            [r['approval'] for r in records[1::2]],
            ['confirm', 'remembered', 'confirm', 'confirm', 'remembered'],
        )

    def read_ask_run(self, answers, calls):
        rules = self.rules([
            {'tool': 'Read', 'match': '**/.env', 'decision': 'ask'},
        ])
        audit = self.dir / 'read-ask-audit.jsonl'
        self.server.responses = [(200, tools(*calls))] + [(200, mock.ANSWER)]
        command = [
            str(mock.BIN), '-p', 'run', '--root', str(self.root),
            '--allow-read', 'a.txt', '--allow-read', '.env',
            '--rules', rules, '--rules-audit', str(audit),
        ]
        with subprocess.Popen(
            command, env=self.env, stdin=subprocess.PIPE,
            stdout=subprocess.PIPE, stderr=subprocess.PIPE,
        ) as proc:
            timer = threading.Timer(15, proc.kill)
            timer.start()
            log = b''
            prompts = []

            def answer(suffix):
                nonlocal log
                while line := proc.stderr.readline():
                    log += line
                    if line.startswith(b'Confirm '):
                        token = line.split()[1]
                        proc.stdin.write(token + suffix)
                        proc.stdin.flush()
                        prompts.append(token)
                        return True
                return False

            try:
                for suffix in answers:
                    self.assertTrue(answer(suffix), log)
                mock.close_stdin(proc)
                out, err = proc.communicate(timeout=10)
                self.assertEqual(proc.returncode, 0, log + err)
            finally:
                timer.cancel()
                if proc.poll() is None:
                    proc.kill()
        records = [
            json.loads(line) for line in audit.read_text(encoding='utf-8').splitlines()
        ]
        return prompts, log + err, records

    def test_read_ask_rules_confirm_before_reading_and_remember_the_call(self):
        (self.root / 'a.txt').write_text('AAA', encoding='utf-8')
        (self.root / '.env').write_text('SECRET=1', encoding='utf-8')
        # One batch of three calls: the stream parser keys deltas by index, so
        # each call needs its own index (and therefore its own id).
        read = lambda n, path: frame('Read', dict(file_path=path), index=n)
        prompts, log, records = self.read_ask_run(
            [b'!\n'], [read(0, 'a.txt'), read(1, '.env'), read(2, '.env')]
        )
        # a.txt never prompts; .env prompts once and the exact repeat is remembered.
        self.assertEqual(len(prompts), 1, log)
        self.assertIn(b'READ .env', log)
        results = self.tool_results(self.server.requests[-1])
        self.assertEqual(results, ['AAA', 'SECRET=1', 'SECRET=1'])
        # Read batches audit every precheck first and then every result.
        self.assertEqual([r['phase'] for r in records], ['precheck'] * 3 + ['result'] * 3)
        self.assertEqual([r['decision'] for r in records[:3]], ['allow', 'ask', 'ask'])
        self.assertEqual(
            [r['approval'] for r in records[3:]], ['auto', 'confirm', 'remembered']
        )
        self.assertTrue(all(r['status'] == 'ok' for r in records[3:]))

    def test_read_ask_rules_once_prompts_again_and_decline_skips_the_file(self):
        (self.root / 'a.txt').write_text('AAA', encoding='utf-8')
        (self.root / '.env').write_text('SECRET=1', encoding='utf-8')
        read = lambda n, path: frame('Read', dict(file_path=path), index=n)
        prompts, log, records = self.read_ask_run(
            [b'\n', b'no\n'], [read(0, 'a.txt'), read(1, '.env'), read(2, '.env')]
        )
        self.assertEqual(len(prompts), 2, log)
        results = self.tool_results(self.server.requests[-1])
        self.assertEqual(results, ['AAA', 'SECRET=1', 'Declined'])
        self.assertEqual(
            [r['approval'] for r in records[3:]], ['auto', 'confirm', 'confirm']
        )
        self.assertEqual([r['status'] for r in records[3:]], ['ok', 'ok', 'declined'])

    def test_rules_audit_records_denial_reasons(self):
        (self.root / 'ok.txt').write_text('hello', encoding='utf-8')
        audit = self.dir / 'deny-audit.jsonl'
        self.server.responses = [
            (200, tools(frame('Read', dict(file_path='ok.txt')))),
            (200, mock.ANSWER),
        ]
        proc = self.run_plain('--root', str(self.root), '--rules-audit', str(audit))
        self.assertEqual(proc.returncode, 0, proc.stderr)
        records = [json.loads(line) for line in audit.read_text(encoding='utf-8').splitlines()]
        self.assertEqual([r['phase'] for r in records], ['precheck', 'result'])
        self.assertNotIn('reason', records[0])
        self.assertEqual(records[1]['status'], 'denied')
        self.assertEqual(records[1]['approval'], 'none')
        self.assertEqual(records[1]['reason'], 'base_deny')
        self.assertNotIn('message', records[1])
        self.assertEqual(self.tool_results(self.server.requests[-1]), ['Tool denied'])

        audit = self.dir / 'missing-audit.jsonl'
        self.server.requests.clear()
        self.server.responses = [
            (200, tools({**frame('Read', dict(file_path='missing.txt')), 'id': f'm{i}'}))
            for i in range(4)
        ] + [(200, mock.ANSWER)]
        proc = self.run_plain(
            '--root', str(self.root), '--share-project', '--rules-audit', str(audit),
        )
        self.assertEqual(proc.returncode, 0, proc.stderr)
        records = [json.loads(line) for line in audit.read_text(encoding='utf-8').splitlines()]
        self.assertEqual(len(records), 8)
        prechecks = [r for r in records if r['phase'] == 'precheck']
        results = [r for r in records if r['phase'] == 'result']
        self.assertEqual(len(prechecks), 4)
        self.assertTrue(all('reason' not in r for r in prechecks))
        self.assertEqual(
            [r['reason'] for r in results],
            ['read_unavailable', 'read_unavailable', 'read_unavailable', 'repeated_denial'],
        )
        self.assertTrue(all(r['status'] == 'denied' for r in results))
        self.assertTrue(all('message' not in r for r in results))
        self.assertEqual(results[-1]['approval'], 'none')
        self.assertTrue(
            self.tool_results(self.server.requests[-1])[-1].startswith(
                'Tool denied: repeated attempts for Read'
            )
        )

    def test_rules_audit_records_failure_reason(self):
        audit = self.dir / 'fail-audit.jsonl'
        self.server.responses = [
            (200, tools(frame('Skill', dict(name='missing-skill')))),
            (200, mock.ANSWER),
        ]
        proc = self.run_plain(
            '--root', str(self.root), '--share-project',
            '--rules-audit', str(audit),
        )
        self.assertEqual(proc.returncode, 0, proc.stderr)
        records = [json.loads(line) for line in audit.read_text(encoding='utf-8').splitlines()]
        self.assertEqual([r['phase'] for r in records], ['precheck', 'result'])
        self.assertEqual(records[1]['tool'], 'Skill')
        self.assertEqual(records[1]['status'], 'failed')
        self.assertIn('Unknown skill', records[1]['message'])
        self.assertNotIn('content', records[1])

    def test_rules_audit_rotation_and_lock_sidecar(self):
        (self.root / 'ok.txt').write_text('hello', encoding='utf-8')
        audit = self.dir / 'audit.jsonl'
        old = 'old-line\n' * 120
        audit.write_text(old, encoding='utf-8')
        self.env['RCC_AUDIT_ROTATE_BYTES'] = '1024'
        self.server.responses = [
            (200, tools(frame('Read', dict(file_path='ok.txt')))),
            (200, mock.ANSWER),
        ]
        proc = self.run_plain(
            '--root', str(self.root), '--share-project',
            '--rules-audit', str(audit),
        )
        self.assertEqual(proc.returncode, 0, proc.stderr)
        backup = self.dir / 'audit.jsonl.1'
        self.assertTrue(backup.exists())
        self.assertEqual(backup.read_text(encoding='utf-8'), old)
        records = [json.loads(line) for line in audit.read_text(encoding='utf-8').splitlines()]
        self.assertEqual([r['phase'] for r in records], ['precheck', 'result'])
        self.assertEqual(records[0]['target'], 'ok.txt')
        self.assertTrue((self.dir / 'audit.jsonl.lock').exists())
        self.server.requests.clear()
        self.env['RCC_AUDIT_ROTATE_BYTES'] = '10'
        fresh = self.dir / 'fresh.jsonl'
        proc = self.run_plain(
            '--root', str(self.root), '--share-project',
            '--rules-audit', str(fresh),
        )
        self.assertEqual(proc.returncode, 2, proc.stderr)
        self.assertIn(b'RCC_AUDIT_ROTATE_BYTES', proc.stderr)
        self.assertFalse(self.server.requests)
        self.assertFalse(fresh.exists())

    def test_rules_audit_multi_generation_rotation(self):
        (self.root / 'ok.txt').write_text('hello', encoding='utf-8')
        audit = self.dir / 'audit.jsonl'
        current = 'current-line\n' * 120
        audit.write_text(current, encoding='utf-8')
        (self.dir / 'audit.jsonl.1').write_text('one\n', encoding='utf-8')
        (self.dir / 'audit.jsonl.2').write_text('two\n', encoding='utf-8')
        self.env['RCC_AUDIT_ROTATE_BYTES'] = '1024'
        self.env['RCC_AUDIT_ROTATE_GENERATIONS'] = '3'
        self.server.responses = [
            (200, tools(frame('Read', dict(file_path='ok.txt')))),
            (200, mock.ANSWER),
        ]
        proc = self.run_plain(
            '--root', str(self.root), '--share-project',
            '--rules-audit', str(audit),
        )
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertEqual((self.dir / 'audit.jsonl.1').read_text(encoding='utf-8'), current)
        self.assertEqual((self.dir / 'audit.jsonl.2').read_text(encoding='utf-8'), 'one\n')
        self.assertEqual((self.dir / 'audit.jsonl.3').read_text(encoding='utf-8'), 'two\n')
        records = [json.loads(line) for line in audit.read_text(encoding='utf-8').splitlines()]
        self.assertEqual([r['phase'] for r in records], ['precheck', 'result'])
        self.assertEqual(records[0]['target'], 'ok.txt')
        self.server.requests.clear()
        for index, bad in enumerate(('0', '17', 'x')):
            self.env['RCC_AUDIT_ROTATE_GENERATIONS'] = bad
            fresh = self.dir / f'fresh-{index}.jsonl'
            proc = self.run_plain(
                '--root', str(self.root), '--share-project',
                '--rules-audit', str(fresh),
            )
            self.assertEqual(proc.returncode, 2, proc.stderr)
            self.assertIn(b'RCC_AUDIT_ROTATE_GENERATIONS', proc.stderr)
            self.assertFalse(self.server.requests)
            self.assertFalse(fresh.exists())

    def test_project_rules_merge_with_cli_rules(self):
        (self.root / '.rcc').mkdir()
        (self.root / '.rcc' / 'rules.json').write_text(json.dumps({'rules': [
            {'tool': 'Shell', 'match': 'echo project*', 'decision': 'allow'},
        ]}), encoding='utf-8')
        cli = self.rules([
            {'tool': 'Shell', 'match': 'echo blocked*', 'decision': 'deny'},
        ])
        self.server.responses = [
            (200, tools(frame('Shell', dict(command='echo project ok')))),
            (200, tools(frame('Shell', dict(command='echo blocked')))),
            (200, mock.ANSWER),
        ]
        proc = self.run_plain(
            '--root', str(self.root), '--allow-shell',
            '--rules', cli, '--trust-rules', str(self.root),
        )
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertNotIn(b'Confirm', proc.stderr)
        results = self.tool_results(self.server.requests[-1])
        self.assertEqual(len(results), 2)
        self.assertIn('exit_code: 0', results[0])
        self.assertIn('project ok', results[0])
        self.assertEqual(results[1], 'Tool denied')

    def test_trust_rules_missing_layout_rejected_before_network(self):
        proc = self.run_plain(
            '--root', str(self.root), '--share-project',
            '--trust-rules', str(self.root),
        )
        self.assertEqual(proc.returncode, 2, proc.stderr)
        self.assertIn(b'Missing .rcc/rules.json', proc.stderr)
        self.assertFalse(self.server.requests)
        good = self.rules([
            {'tool': 'Read', 'match': 'ok.txt', 'decision': 'deny'},
        ])
        proc = subprocess.run(
            [str(mock.BIN), 'chat', '--resume', 'abc', '--trust-rules', str(self.root)],
            env=self.env, input=b'', capture_output=True, timeout=10,
        )
        self.assertEqual(proc.returncode, 2, proc.stderr)
        self.assertFalse(self.server.requests)

    def test_project_rules_auto_discovered_deny_only(self):
        (self.root / 'ok.txt').write_text('hello', encoding='utf-8')
        (self.root / 'secret.txt').write_text('hidden', encoding='utf-8')
        state = self.root / '.rcc'
        state.mkdir()
        rules = state / 'rules.json'
        rules.write_text(json.dumps({'rules': [
            {'tool': 'Read', 'match': 'secret.txt', 'decision': 'deny'},
        ]}), encoding='utf-8')
        self.server.responses = [
            (200, tools(frame('Read', dict(file_path='secret.txt')))),
            (200, tools(frame('Read', dict(file_path='ok.txt')))),
            (200, mock.ANSWER),
        ]
        proc = self.run_plain('--root', str(self.root), '--share-project')
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertEqual(
            self.tool_results(self.server.requests[-1]), ['Tool denied', 'hello']
        )

        self.server.requests.clear()
        rules.write_text(json.dumps({'rules': [
            {'tool': 'Shell', 'match': 'echo *', 'decision': 'allow'},
        ]}), encoding='utf-8')
        proc = self.run_plain('--root', str(self.root), '--share-project')
        self.assertEqual(proc.returncode, 2, proc.stderr)
        self.assertIn(b'only supports deny rules', proc.stderr)
        self.assertFalse(self.server.requests)

        self.server.requests.clear()
        rules.write_text(json.dumps({'rules': [
            {'tool': 'Read', 'match': 'secret.txt', 'decision': 'deny'},
        ]}), encoding='utf-8')
        self.env['RCC_NO_PROJECT_RULES'] = '1'
        self.server.responses = [
            (200, tools(frame('Read', dict(file_path='secret.txt')))),
            (200, mock.ANSWER),
        ]
        proc = self.run_plain('--root', str(self.root), '--share-project')
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertEqual(self.tool_results(self.server.requests[-1]), ['hidden'])

        self.env['RCC_NO_PROJECT_RULES'] = '2'
        self.server.requests.clear()
        proc = self.run_plain('--root', str(self.root), '--share-project')
        self.assertEqual(proc.returncode, 2, proc.stderr)
        self.assertIn(b'RCC_NO_PROJECT_RULES must be 0 or 1', proc.stderr)
        self.assertFalse(self.server.requests)

    def test_chat_trust_rules_allows_allow_rules(self):
        state = self.root / '.rcc'
        state.mkdir()
        (state / 'rules.json').write_text(json.dumps({'rules': [
            {'tool': 'Shell', 'match': 'echo *', 'decision': 'allow'},
        ]}), encoding='utf-8')
        trusted = subprocess.run(
            [str(mock.BIN), 'chat', '--no-save', '--root', str(self.root),
             '--allow-shell', '--trust-rules', str(self.root)],
            env=self.env, input=b'/exit\n', capture_output=True, timeout=15
        )
        self.assertEqual(trusted.returncode, 0, trusted.stderr)
        self.assertFalse(self.server.requests)
        implicit = subprocess.run(
            [str(mock.BIN), 'chat', '--no-save', '--root', str(self.root),
             '--allow-shell'],
            env=self.env, input=b'/exit\n', capture_output=True, timeout=15
        )
        self.assertEqual(implicit.returncode, 2, implicit.stderr)
        self.assertIn(b'only supports deny rules', implicit.stderr)
        self.assertFalse(self.server.requests)

    def test_invalid_and_duplicate_rules_fail_before_network(self):
        bad = self.rules([
            {'tool': 'Glob', 'match': '*', 'decision': 'ask'},
        ])
        proc = self.run_plain(
            '--root', str(self.root), '--share-project', '--rules', bad
        )
        self.assertEqual(proc.returncode, 2, proc.stderr)
        self.assertIn(b'Ask is only supported', proc.stderr)
        self.assertFalse(self.server.requests)

        for rule, message in [
            ({'tool': 'Read', 'match': 'ok.txt', 'decision': 'deny', 'arguments': {'a': 'b'}},
             b'arguments is only supported for Mcp rules'),
            ({'tool': 'Mcp', 'match': 'mcp__demo__*', 'decision': 'deny', 'arguments': {'a': 1}},
             b'Invalid rules file'),
            ({'tool': 'Mcp', 'match': 'mcp__demo__*', 'decision': 'deny',
             'arguments': {'a': '{'}}, b'Invalid glob in rules file'),
            ({'tool': 'Mcp', 'match': 'mcp__demo__*', 'decision': 'deny', 'arguments': {'a': ''}},
             b'Invalid match pattern in rules file'),
        ]:
            proc = self.run_plain(
                '--root', str(self.root), '--share-project', '--rules', self.rules([rule])
            )
            self.assertEqual(proc.returncode, 2, proc.stderr)
            self.assertIn(message, proc.stderr)
            self.assertFalse(self.server.requests)

        good = self.rules([
            {'tool': 'Read', 'match': 'ok.txt', 'decision': 'deny'},
        ])
        proc = self.run_plain(
            '--root', str(self.root), '--share-project', '--rules', good, '--rules', good
        )
        self.assertEqual(proc.returncode, 2, proc.stderr)
        self.assertFalse(self.server.requests)

        proc = subprocess.run(
            [str(mock.BIN), 'chat', '--resume', 'abc', '--rules', good],
            env=self.env, input=b'', capture_output=True, timeout=10,
        )
        self.assertEqual(proc.returncode, 2, proc.stderr)
        self.assertFalse(self.server.requests)


if __name__ == '__main__':
    unittest.main()
