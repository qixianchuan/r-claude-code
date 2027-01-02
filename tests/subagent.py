"""Synchronous read-only subagent contracts: fresh context, shared snapshot, 8 KiB summary."""
import json
import re
import subprocess
import threading
import unittest

import network as mock
import session


def call_event(name, args, call_id='s1', index=0):
    call = dict(index=index, id=call_id, type='function', function=dict(
        name=name, arguments=json.dumps(args)))
    return mock.event(dict(tool_calls=[call]), 'tool_calls') + mock.DONE


def answer(text):
    return mock.event(dict(content=text), 'stop') + mock.DONE


def names(body):
    return [tool['function']['name'] for tool in body.get('tools', [])]


class Subagent(unittest.TestCase):
    def setUp(self):
        session.Session.setUp(self)
        (self.root / 'a.txt').write_text('secret-alpha', encoding='utf-8')

    def cli(self, *args, text='', code=0, cwd=None, env=None):
        return session.Session.cli(self, *args, text=text, code=code, cwd=cwd, env=env or self.env)

    def test_subagent_has_fresh_context_same_readonly_snapshot_and_summary(self):
        self.server.responses = [
            (200, call_event('Subagent', {'prompt': 'summarize a.txt'})),
            (200, mock.read('a.txt') + mock.DONE),
            (200, answer('inner summary')),
            (200, answer('outer final')),
        ]
        out, _ = self.cli('-p', 'ask', '--root', '.', '--allow-read', 'a.txt', '--allow-subagent')
        self.assertEqual(out, 'outer final\n')
        self.assertEqual(len(self.server.requests), 4)

        parent = self.server.requests[0][2]
        self.assertEqual(names(parent), ['Read', 'Subagent', 'Skill'])
        subagent_tool = next(
            tool for tool in parent['tools'] if tool['function']['name'] == 'Subagent')
        params = subagent_tool['function']['parameters']
        self.assertEqual(params['required'], ['prompt'])
        self.assertEqual(params['properties']['description']['type'], 'string')
        self.assertEqual(params['properties']['description']['maxLength'], 120)
        self.assertEqual(parent['messages'][0]['role'], 'system')
        self.assertIn('builtin:rust-review', parent['messages'][0]['content'])
        self.assertEqual(parent['messages'][1], {'role': 'user', 'content': 'ask'})

        inner = self.server.requests[1][2]
        self.assertEqual(names(inner), ['Read'])
        self.assertNotIn('Skill', names(inner))
        self.assertEqual(inner['messages'], [{'role': 'user', 'content': 'summarize a.txt'}])
        self.assertNotIn('ask', json.dumps(inner['messages']))
        self.assertNotIn('builtin:rust-review', json.dumps(inner))

        inner_after_read = self.server.requests[2][2]
        self.assertEqual([m['role'] for m in inner_after_read['messages']], ['user', 'assistant', 'tool'])
        self.assertIn('secret-alpha', inner_after_read['messages'][-1]['content'])

        final_parent = self.server.requests[3][2]
        self.assertEqual([m['role'] for m in final_parent['messages']], ['system', 'user', 'assistant', 'tool'])
        self.assertEqual(final_parent['messages'][-1]['content'], 'inner summary')
        self.assertNotIn('secret-alpha', json.dumps(final_parent, ensure_ascii=False))

    def test_subagent_inherits_project_preferences(self):
        (self.root / 'RCC.md').write_text('answer in project style', encoding='utf-8')
        responses = [
            (200, call_event('Subagent', {'prompt': 'summarize a.txt'})),
            (200, mock.read('a.txt') + mock.DONE),
            (200, answer('inner summary')),
            (200, answer('outer final')),
        ]
        args = ('-p', 'ask', '--root', '.', '--allow-read', 'a.txt', '--allow-subagent')
        self.server.responses = list(responses)
        out, _ = self.cli(*args)
        self.assertEqual(out, 'outer final\n')
        parent = self.server.requests[0][2]
        self.assertEqual([m['role'] for m in parent['messages']], ['system', 'user', 'user'])
        head = {'role': 'user',
                'content': 'Project preferences from RCC.md:\nanswer in project style'}
        self.assertEqual(parent['messages'][1], head)

        inner = self.server.requests[1][2]
        self.assertEqual([m['role'] for m in inner['messages']], ['system', 'user', 'user'])
        self.assertEqual(inner['messages'][1], head)
        self.assertEqual(inner['messages'][2], {'role': 'user', 'content': 'summarize a.txt'})
        self.assertNotIn('builtin:rust-review', json.dumps(inner))
        self.assertEqual(names(inner), ['Read'])
        inner_after_read = self.server.requests[2][2]
        self.assertEqual(
            [m['role'] for m in inner_after_read['messages']],
            ['system', 'user', 'user', 'assistant', 'tool'])
        self.assertEqual(inner_after_read['messages'][1], head)

        self.server.requests.clear()
        self.server.responses = list(responses)
        out, _ = self.cli(*args, env=dict(self.env, RCC_NO_RCC='1'))
        self.assertEqual(out, 'outer final\n')
        inner = self.server.requests[1][2]
        self.assertNotIn('Project preferences', json.dumps(inner))
        self.assertEqual(inner['messages'], [{'role': 'user', 'content': 'summarize a.txt'}])

    def test_summary_truncated_to_8k_bytes(self):
        long = '蓝' * 3000
        self.server.responses = [
            (200, call_event('Subagent', {'prompt': 'summarize'})),
            (200, answer(long)),
            (200, answer('done')),
        ]
        out, _ = self.cli('-p', 'ask', '--root', '.', '--allow-read', 'a.txt', '--allow-subagent')
        self.assertEqual(out, 'done\n')
        final = self.server.requests[-1][2]
        summary = final['messages'][-1]['content']
        self.assertLessEqual(len(summary.encode('utf-8')), 8192)
        self.assertTrue(summary.endswith('[subagent summary truncated to 8 KiB]'))
        self.assertTrue(summary.startswith('蓝'))

    def test_flag_default_deny_validation_and_share_project_child_tools(self):
        self.server.responses = [(200, mock.ANSWER)]
        self.cli('-p', 'hi', '--root', '.', '--allow-read', 'a.txt')
        self.assertNotIn('Subagent', names(self.server.requests[-1][2]))

        before = len(self.server.requests)
        for args in [
            ['-p', 'hi', '--root', '.', '--allow-subagent'],
            ['-p', 'hi', '--root', '.', '--allow-edit', 'a.txt', '--allow-subagent'],
            ['-p', 'hi', '--root', '.', '--allow-shell', '--allow-subagent'],
        ]:
            self.cli(*args, code=2)
        self.assertEqual(len(self.server.requests), before)

        self.server.responses = [
            (200, call_event('Subagent', {'prompt': 'look around'})),
            (200, answer('inner')),
            (200, answer('outer')),
        ]
        out, _ = self.cli('-p', 'hi', '--root', '.', '--share-project', '--allow-subagent')
        self.assertEqual(out, 'outer\n')
        inner = self.server.requests[-2][2]
        self.assertEqual(names(inner), ['Read', 'Glob', 'Grep'])
        self.assertNotIn('Subagent', names(inner))

    def test_subagent_is_not_recursive_and_inner_budget_limits(self):
        call = call_event('Subagent', {'prompt': 'try nested'})
        self.server.responses = [
            (200, call),
            (200, call),
            (200, call),
            (200, call),
            (200, call),
            (200, answer('outer final')),
        ]
        out, _ = self.cli('-p', 'ask', '--root', '.', '--allow-read', 'a.txt', '--allow-subagent')
        self.assertEqual(out, 'outer final\n')
        self.assertEqual(len(self.server.requests), 6)
        for index in range(1, 5):
            self.assertEqual(names(self.server.requests[index][2]), ['Read'])
        result = self.server.requests[-1][2]['messages'][-1]['content']
        self.assertIn('Subagent failed: Limit', result)

    def test_subagent_usage_counts_toward_parent(self):
        def with_usage(wire, total):
            frame = (b'data: {"choices":[],"usage":{"total_tokens":'
                     + str(total).encode() + b'}}\r\n\r\n')
            return wire[:-len(mock.DONE)] + frame + mock.DONE
        self.server.responses = [
            (200, with_usage(call_event('Subagent', {'prompt': 'summarize a.txt'}), 10)),
            (200, with_usage(mock.read('a.txt') + mock.DONE, 20)),
            (200, answer('inner summary')),
            (200, with_usage(answer('outer final'), 40)),
        ]
        out, _ = self.cli(
            'chat', '--root', '.', '--allow-read', 'a.txt', '--allow-subagent',
            text='ask\n/usage\n')
        self.assertIn('reported_tokens=70 missing_requests=1', out)
        self.assertEqual(len(self.server.requests), 4)

    def test_subagent_ask_rule_requires_confirmation(self):
        rules = self.root / 'rules.json'
        rules.write_text(json.dumps({'rules': [
            {'tool': 'Subagent', 'match': 'summarize *', 'decision': 'ask'},
        ]}), encoding='utf-8')
        args = [
            str(mock.BIN), '-p', 'ask', '--root', str(self.root),
            '--allow-read', 'a.txt', '--allow-subagent', '--rules', str(rules),
        ]

        def run(responses, reply):
            self.server.responses = responses
            before = len(self.server.requests)
            with subprocess.Popen(
                args, cwd=self.root, env=self.env, stdin=subprocess.PIPE,
                stdout=subprocess.PIPE, stderr=subprocess.PIPE,
            ) as p:
                timer = threading.Timer(8, p.kill)
                timer.start()
                try:
                    preview = b''
                    token = None
                    for line in p.stderr:
                        preview += line
                        match = re.match(rb'^Confirm (\d{6}) ', line)
                        if match:
                            token = match[1]
                            break
                    self.assertIsNotNone(token, preview)
                    self.assertIn(b'SUBAGENT', preview)
                    self.assertIn(b'description Summarize the file', preview)
                    self.assertIn(b'summarize a.txt', preview)
                    answer = token if reply else b'no'
                    out, err = p.communicate(answer + b'\n', timeout=5)
                    self.assertEqual(p.returncode, 0, err)
                    return out.decode(), self.server.requests[before:]
                finally:
                    timer.cancel()
                    if p.poll() is None:
                        p.kill()

        out, requests = run([
            (200, call_event('Subagent', {
                'prompt': 'summarize a.txt', 'description': 'Summarize the file'})),
            (200, answer('inner summary')),
            (200, answer('outer final')),
        ], True)
        self.assertEqual(out, 'outer final\n')
        self.assertEqual(len(requests), 3)
        self.assertEqual(requests[1][2]['messages'], [
            {'role': 'user', 'content': 'summarize a.txt'},
        ])

        out, requests = run([
            (200, call_event('Subagent', {
                'prompt': 'summarize a.txt', 'description': 'Summarize the file'})),
            (200, answer('outer final')),
        ], False)
        self.assertEqual(out, 'outer final\n')
        self.assertEqual(len(requests), 2)
        self.assertIn('Declined', json.dumps(requests[1][2]['messages'], ensure_ascii=False))

    def test_chat_accepts_allow_subagent(self):
        self.server.responses = [(200, mock.ANSWER)]
        out, _ = self.cli(
            'chat', '--root', '.', '--allow-read', 'a.txt', '--allow-subagent', text='hi\n')
        self.assertEqual(out, '蓝色\n')
        self.assertIn('Subagent', names(self.server.requests[-1][2]))


if __name__ == '__main__':
    unittest.main()
