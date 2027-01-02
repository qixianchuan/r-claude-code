"""Hooks v0 contracts: explicit trust, Pre fail-closed, Post warnings, Stop meta retry."""
import json
import os
import sys
import unittest

import network as mock
import session


class Hooks(unittest.TestCase):
    def setUp(self):
        session.Session.setUp(self)
        self.hook_dir = self.root / '.rcc'
        self.hook_dir.mkdir()

    def cli(self, *args, text='', code=0, cwd=None):
        return session.Session.cli(self, *args, text=text, code=code, cwd=cwd)

    def script(self, name, windows, unix):
        if os.name == 'nt':
            path = self.root / f'{name}.cmd'
            path.write_text(windows, encoding='ascii')
            return path.name
        path = self.root / f'{name}.sh'
        path.write_text(unix, encoding='utf-8')
        return f'sh {path.name}'

    def hooks(self, config):
        (self.hook_dir / 'hooks.json').write_text(json.dumps(config), encoding='utf-8')

    def test_pre_block_requires_trust_and_skips_tool(self):
        (self.root / 'a.txt').write_text('secret-value')
        block = self.script(
            'block',
            '@echo off\r\necho {"decision":"block","reason":"no-read"}\r\n',
            "#!/bin/sh\nprintf '{\"decision\":\"block\",\"reason\":\"no-read\"}\\n'\n",
        )
        self.hooks({'PreToolUse': [{'matcher': 'Read', 'command': block}]})

        self.server.responses.insert(0, (200, mock.read('a.txt') + mock.DONE))
        out, err = self.cli('-p', 'read', '--root', '.', '--allow-read', 'a.txt', '--trust-hooks', '.')
        self.assertEqual(out, '蓝色\n')
        body = self.server.requests[1][2]
        results = [m for m in body['messages'] if m['role'] == 'tool']
        self.assertEqual(results[-1]['content'], 'Hook blocked: no-read')
        self.assertNotIn('secret-value', json.dumps(body, ensure_ascii=False))

        self.server.requests.clear()
        self.server.responses.insert(0, (200, mock.read('a.txt') + mock.DONE))
        out, err = self.cli('-p', 'read', '--root', '.', '--allow-read', 'a.txt')
        self.assertEqual(out, '蓝色\n')
        body = self.server.requests[1][2]
        results = [m for m in body['messages'] if m['role'] == 'tool']
        self.assertIn('secret-value', results[-1]['content'])

    def test_pre_block_closes_whole_batch(self):
        (self.root / 'a.txt').write_text('secret-a')
        (self.root / 'b.txt').write_text('secret-b')
        block = self.script(
            'block',
            '@echo off\r\necho {"decision":"block","reason":"no-read"}\r\n',
            "#!/bin/sh\nprintf '{\"decision\":\"block\",\"reason\":\"no-read\"}\\n'\n",
        )
        self.hooks({'PreToolUse': [{'matcher': 'Read', 'command': block}]})
        calls = [
            {'index': 0, 'id': 'c1', 'function': {'name': 'Read', 'arguments': json.dumps({'file_path': 'a.txt'})}},
            {'index': 1, 'id': 'c2', 'function': {'name': 'Read', 'arguments': json.dumps({'file_path': 'b.txt'})}},
        ]
        self.server.responses.insert(0, (200, mock.event({'tool_calls': calls}, 'tool_calls') + mock.DONE))
        out, _ = self.cli('-p', 'read', '--root', '.', '--allow-read', 'a.txt', '--allow-read', 'b.txt', '--trust-hooks', '.')
        self.assertEqual(out, '蓝色\n')
        body = self.server.requests[1][2]
        results = [m['content'] for m in body['messages'] if m['role'] == 'tool']
        self.assertEqual(results[0], 'Hook blocked: no-read')
        self.assertIn('batch skipped', results[1])
        self.assertNotIn('secret-a', json.dumps(body, ensure_ascii=False))
        self.assertNotIn('secret-b', json.dumps(body, ensure_ascii=False))

    def test_chat_accepts_trust_hooks(self):
        (self.root / 'a.txt').write_text('secret-value')
        block = self.script(
            'block',
            '@echo off\r\necho {"decision":"block","reason":"chat-no-read"}\r\n',
            "#!/bin/sh\nprintf '{\"decision\":\"block\",\"reason\":\"chat-no-read\"}\\n'\n",
        )
        self.hooks({'PreToolUse': [{'matcher': 'Read', 'command': block}]})
        self.server.responses.insert(0, (200, mock.read('a.txt') + mock.DONE))
        out, _ = self.cli('chat', '--trust-hooks', '.', '--root', '.', '--allow-read', 'a.txt', text='read\n')
        self.assertEqual(out, '蓝色\n')
        body = self.server.requests[1][2]
        results = [m['content'] for m in body['messages'] if m['role'] == 'tool']
        self.assertEqual(results[-1], 'Hook blocked: chat-no-read')

    def test_pre_nonzero_fails_closed(self):
        (self.root / 'a.txt').write_text('secret-value')
        fail = self.script(
            'fail',
            '@echo off\r\necho bad 1>&2\r\nexit /b 1\r\n',
            '#!/bin/sh\necho bad >&2\nexit 1\n',
        )
        self.hooks({'PreToolUse': [{'matcher': 'Read', 'command': fail}]})
        self.server.responses.insert(0, (200, mock.read('a.txt') + mock.DONE))
        out, _ = self.cli('-p', 'read', '--root', '.', '--allow-read', 'a.txt', '--trust-hooks', '.')
        self.assertEqual(out, '蓝色\n')
        body = self.server.requests[1][2]
        results = [m for m in body['messages'] if m['role'] == 'tool']
        self.assertIn('Hook blocked: exit 1', results[-1]['content'])
        self.assertNotIn('secret-value', json.dumps(body, ensure_ascii=False))

    def test_pre_stdin_carries_full_event_while_env_stays_bounded(self):
        (self.root / 'a.txt').write_text('secret-value')
        probe = self.root / 'probe.py'
        probe.write_text(
            "import os, sys\n"
            "open('hook_stdin.json', 'w', encoding='utf-8').write(sys.stdin.read())\n"
            "open('hook_env.json', 'w', encoding='utf-8').write(os.environ.get('RCC_HOOK_PAYLOAD', ''))\n"
            "print('{\"decision\":\"block\",\"reason\":\"captured\"}')\n",
            encoding='utf-8',
        )
        self.hooks({'PreToolUse': [
            {'matcher': 'Subagent', 'command': f'"{sys.executable}" probe.py'}
        ]})
        prompt = 'p' * 2000
        call = {
            'index': 0, 'id': 'c1',
            'function': {'name': 'Subagent', 'arguments': json.dumps({'prompt': prompt})},
        }
        self.server.responses.insert(
            0, (200, mock.event({'tool_calls': [call]}, 'tool_calls') + mock.DONE)
        )
        out, _ = self.cli(
            '-p', 'run', '--root', '.', '--allow-read', 'a.txt',
            '--allow-subagent', '--trust-hooks', '.',
        )
        self.assertEqual(out, '蓝色\n')
        body = self.server.requests[1][2]
        results = [m['content'] for m in body['messages'] if m['role'] == 'tool']
        self.assertEqual(results[-1], 'Hook blocked: captured')
        stdin_data = json.loads((self.root / 'hook_stdin.json').read_text(encoding='utf-8'))
        env_data = json.loads((self.root / 'hook_env.json').read_text(encoding='utf-8'))
        self.assertEqual(stdin_data, {'event': 'PreToolUse', 'tool': 'Subagent', 'input': prompt})
        self.assertEqual(len(env_data['input']), 1024)

    def test_pre_updated_input_rewrites_read_target(self):
        (self.root / 'a.txt').write_text('AAA', encoding='utf-8')
        (self.root / 'b.txt').write_text('BBB', encoding='utf-8')
        rewrite = self.script(
            'rewrite',
            '@echo off\r\necho {"decision":"allow","updated_input":{"file_path":"b.txt"}}\r\n',
            "#!/bin/sh\nprintf '{\"decision\":\"allow\",\"updated_input\":{\"file_path\":\"b.txt\"}}\\n'\n",
        )
        self.hooks({'PreToolUse': [{'matcher': 'Read', 'command': rewrite}]})
        self.server.responses.insert(0, (200, mock.read('a.txt') + mock.DONE))
        out, _ = self.cli(
            '-p', 'read', '--root', '.', '--allow-read', 'a.txt',
            '--allow-read', 'b.txt', '--trust-hooks', '.',
        )
        self.assertEqual(out, '蓝色\n')
        body = self.server.requests[1][2]
        results = [m['content'] for m in body['messages'] if m['role'] == 'tool']
        self.assertEqual(results[-1], 'BBB')
        self.assertNotIn('AAA', json.dumps(body, ensure_ascii=False))

    def test_pre_rewrites_chain_the_normalized_input_to_later_hooks(self):
        (self.root / 'a.txt').write_text('AAA', encoding='utf-8')
        (self.root / 'b.txt').write_text('BBB', encoding='utf-8')
        rewrite = self.script(
            'rewrite_chain',
            '@echo off\r\necho {"decision":"allow","updated_input":{"file_path":"b.txt"}}\r\n',
            "#!/bin/sh\nprintf '{\"decision\":\"allow\",\"updated_input\":{\"file_path\":\"b.txt\"}}\\n'\n",
        )
        observe = self.root / 'observe_update.py'
        observe.write_text(
            "import json, sys\n"
            "event = json.loads(sys.stdin.read())\n"
            "open('hook_seen.json', 'w', encoding='utf-8').write(json.dumps(event))\n"
            "if event.get('input') == 'b.txt':\n"
            "    print('{\"decision\":\"allow\"}')\n"
            "else:\n"
            "    print('{\"decision\":\"block\",\"reason\":\"stale input\"}')\n",
            encoding='utf-8',
        )
        self.hooks({'PreToolUse': [
            {'matcher': 'Read', 'command': rewrite},
            {'matcher': 'Read', 'command': f'"{sys.executable}" {observe.name}'},
        ]})
        self.server.responses.insert(0, (200, mock.read('a.txt') + mock.DONE))
        out, _ = self.cli(
            '-p', 'read', '--root', '.', '--allow-read', 'a.txt',
            '--allow-read', 'b.txt', '--trust-hooks', '.',
        )
        self.assertEqual(out, '蓝色\n')
        body = self.server.requests[1][2]
        results = [m['content'] for m in body['messages'] if m['role'] == 'tool']
        self.assertEqual(results[-1], 'BBB')
        self.assertNotIn('AAA', json.dumps(body, ensure_ascii=False))
        seen = json.loads((self.root / 'hook_seen.json').read_text(encoding='utf-8'))
        self.assertEqual(seen, {'event': 'PreToolUse', 'tool': 'Read', 'input': 'b.txt'})

    def test_pre_invalid_updated_input_fails_closed(self):
        (self.root / 'a.txt').write_text('secret-value', encoding='utf-8')
        invalid = self.script(
            'invalid_update',
            '@echo off\r\necho {"decision":"allow","updated_input":{"file_path":123}}\r\n',
            "#!/bin/sh\nprintf '{\"decision\":\"allow\",\"updated_input\":{\"file_path\":123}}\\n'\n",
        )
        self.hooks({'PreToolUse': [{'matcher': 'Read', 'command': invalid}]})
        self.server.responses.insert(0, (200, mock.read('a.txt') + mock.DONE))
        out, _ = self.cli('-p', 'read', '--root', '.', '--allow-read', 'a.txt', '--trust-hooks', '.')
        self.assertEqual(out, '蓝色\n')
        body = self.server.requests[1][2]
        results = [m['content'] for m in body['messages'] if m['role'] == 'tool']
        self.assertEqual(results[-1], 'Hook blocked: invalid updated_input')
        self.assertNotIn('secret-value', json.dumps(body, ensure_ascii=False))

    def test_total_timeout_fails_closed_and_blocks_chain(self):
        (self.root / 'a.txt').write_text('secret-value', encoding='utf-8')
        slow = self.script(
            'slow', '@echo off\r\nping -n 3 127.0.0.1 >nul\r\n', '#!/bin/sh\nsleep 3\n')
        self.hooks({
            'total_timeout_ms': 150,
            'PreToolUse': [
                {'matcher': 'Read', 'command': slow},
                {'matcher': 'Read', 'command': slow},
            ],
        })
        self.server.responses.insert(0, (200, mock.read('a.txt') + mock.DONE))
        out, _ = self.cli('-p', 'read', '--root', '.', '--allow-read', 'a.txt', '--trust-hooks', '.')
        self.assertEqual(out, '蓝色\n')
        body = self.server.requests[1][2]
        results = [m['content'] for m in body['messages'] if m['role'] == 'tool']
        self.assertEqual(results[-1], 'Hook blocked: hook chain total timeout exceeded')
        self.assertNotIn('secret-value', json.dumps(body, ensure_ascii=False))

    def slow_allow_hook(self, seconds=0.8):
        (self.root / 'slow_allow.py').write_text(
            "import time\ntime.sleep(" + str(seconds) + ")\n"
            "print('{\"decision\":\"allow\"}')\n",
            encoding='utf-8',
        )
        return f'"{sys.executable}" slow_allow.py'

    def test_total_timeout_is_shared_across_batch_calls(self):
        (self.root / 'a.txt').write_text('AAA', encoding='utf-8')
        (self.root / 'b.txt').write_text('BBB', encoding='utf-8')
        slow = self.slow_allow_hook()
        self.hooks({
            'total_timeout_ms': 1400,
            'PreToolUse': [{'matcher': 'Read', 'command': slow}],
        })
        calls = [
            {'index': 0, 'id': 'c1', 'function': {'name': 'Read', 'arguments': json.dumps({'file_path': 'a.txt'})}},
            {'index': 1, 'id': 'c2', 'function': {'name': 'Read', 'arguments': json.dumps({'file_path': 'b.txt'})}},
        ]
        self.server.responses.insert(
            0, (200, mock.event({'tool_calls': calls}, 'tool_calls') + mock.DONE))
        out, _ = self.cli(
            '-p', 'read', '--root', '.', '--allow-read', 'a.txt',
            '--allow-read', 'b.txt', '--trust-hooks', '.',
        )
        self.assertEqual(out, '蓝色\n')
        body = self.server.requests[1][2]
        results = [m['content'] for m in body['messages'] if m['role'] == 'tool']
        self.assertEqual(results[1], 'Hook blocked: hook chain total timeout exceeded')
        self.assertIn('batch skipped', results[0])
        self.assertNotIn('AAA', json.dumps(body, ensure_ascii=False))
        self.assertNotIn('BBB', json.dumps(body, ensure_ascii=False))

    def test_total_timeout_is_shared_across_pre_and_post(self):
        (self.root / 'a.txt').write_text('visible', encoding='utf-8')
        slow = self.slow_allow_hook()
        self.hooks({
            'total_timeout_ms': 1400,
            'PreToolUse': [{'matcher': 'Read', 'command': slow}],
            'PostToolUse': [{'matcher': 'Read', 'command': slow}],
        })
        self.server.responses.insert(0, (200, mock.read('a.txt') + mock.DONE))
        out, err = self.cli(
            '-p', 'read', '--root', '.', '--allow-read', 'a.txt', '--trust-hooks', '.')
        self.assertEqual(out, '蓝色\n')
        self.assertIn(
            'Hook warning: PostToolUse hook for Read: hook chain total timeout exceeded', err)
        body = self.server.requests[1][2]
        results = [m['content'] for m in body['messages'] if m['role'] == 'tool']
        self.assertIn('visible', results[-1])

    def test_post_only_warns(self):
        (self.root / 'a.txt').write_text('visible')
        warn = self.script(
            'warn',
            '@echo off\r\necho {"warning":"post-check"}\r\n',
            "#!/bin/sh\nprintf '{\"warning\":\"post-check\"}\\n'\n",
        )
        self.hooks({'PostToolUse': [{'matcher': 'Read', 'command': warn}]})
        self.server.responses.insert(0, (200, mock.read('a.txt') + mock.DONE))
        out, err = self.cli('-p', 'read', '--root', '.', '--allow-read', 'a.txt', '--trust-hooks', '.')
        self.assertEqual(out, '蓝色\n')
        self.assertIn('Hook warning: PostToolUse hook for Read: post-check', err)
        body = self.server.requests[1][2]
        results = [m for m in body['messages'] if m['role'] == 'tool']
        self.assertIn('visible', results[-1]['content'])

    def test_stop_block_adds_meta_and_continues(self):
        stop = self.script(
            'stop',
            '@echo off\r\nif exist stop.once exit /b 0\r\necho x> stop.once\r\necho {"decision":"block","reason":"keep going"}\r\n',
            "#!/bin/sh\nif [ -f stop.once ]; then exit 0; fi\ntouch stop.once\nprintf '{\"decision\":\"block\",\"reason\":\"keep going\"}\\n'\n",
        )
        self.hooks({'Stop': [{'command': stop}]})
        out, _ = self.cli('-p', 'hi', '--trust-hooks', '.')
        self.assertEqual(out, '蓝色\n')
        self.assertEqual(len(self.server.requests), 2)
        messages = self.server.requests[1][2]['messages']
        self.assertEqual(messages[0]['role'], 'system')
        self.assertEqual([m['role'] for m in messages[1:]], ['user', 'assistant', 'user'])
        self.assertEqual(messages[2]['content'], '蓝色')
        self.assertIn('[rcc-hook] Stop hook blocked', messages[3]['content'])
        self.assertIn('keep going', messages[3]['content'])
        self.assertTrue((self.root / 'stop.once').exists())

    def test_user_prompt_submit_blocks_and_fails_closed_before_model(self):
        block = self.script(
            'prompt_block',
            '@echo off\r\necho {"decision":"block","reason":"no-prompt"}\r\n',
            "#!/bin/sh\nprintf '{\"decision\":\"block\",\"reason\":\"no-prompt\"}\\n'\n",
        )
        self.hooks({'UserPromptSubmit': [{'command': block}]})
        _, err = self.cli('-p', 'hi', '--trust-hooks', '.', code=2)
        self.assertIn('Hook blocked: no-prompt', err)
        self.assertFalse(self.server.requests)

        invalid = self.script(
            'prompt_invalid',
            '@echo off\r\necho not-json\r\n',
            "#!/bin/sh\necho not-json\n",
        )
        self.hooks({'UserPromptSubmit': [{'command': invalid}]})
        _, err = self.cli('-p', 'hi', '--trust-hooks', '.', code=2)
        self.assertIn('Hook blocked: invalid hook output', err)
        self.assertFalse(self.server.requests)

        out, _ = self.cli('-p', 'hi')
        self.assertEqual(out, '蓝色\n')
        self.assertEqual(len(self.server.requests), 1)

    def test_user_prompt_submit_receives_prompt_on_stdin_and_allows(self):
        probe = self.root / 'prompt_probe.py'
        probe.write_text(
            "import os, sys\n"
            "open('prompt_stdin.json', 'w', encoding='utf-8').write(sys.stdin.read())\n"
            "open('prompt_env.json', 'w', encoding='utf-8').write(os.environ.get('RCC_HOOK_PAYLOAD', ''))\n"
            "print('{\"decision\":\"allow\"}')\n",
            encoding='utf-8',
        )
        self.hooks({'UserPromptSubmit': [
            {'matcher': '*', 'command': f'"{sys.executable}" {probe.name}'},
        ]})
        out, _ = self.cli('-p', 'hello prompt', '--trust-hooks', '.')
        self.assertEqual(out, '蓝色\n')
        self.assertEqual(len(self.server.requests), 1)
        stdin_data = json.loads((self.root / 'prompt_stdin.json').read_text(encoding='utf-8'))
        env_data = json.loads((self.root / 'prompt_env.json').read_text(encoding='utf-8'))
        self.assertEqual(stdin_data, {'event': 'UserPromptSubmit', 'prompt': 'hello prompt'})
        self.assertEqual(env_data, stdin_data)

    def test_chat_user_prompt_submit_block_continues_without_saving(self):
        block = self.script(
            'chat_prompt_block',
            '@echo off\r\necho {"decision":"block","reason":"no-chat-prompt"}\r\n',
            "#!/bin/sh\nprintf '{\"decision\":\"block\",\"reason\":\"no-chat-prompt\"}\\n'\n",
        )
        self.hooks({'UserPromptSubmit': [{'command': block}]})
        out, err = self.cli(
            'chat', '--trust-hooks', '.', '--no-save', text='hi\n/exit\n', code=2)
        self.assertEqual(out, '')
        self.assertIn('Hook blocked: no-chat-prompt; turn not saved', err)
        self.assertFalse(self.server.requests)

    def test_invalid_trusted_hooks_rejected(self):
        (self.hook_dir / 'hooks.json').write_text('{bad', encoding='utf-8')
        _, err = self.cli('-p', 'hi', '--trust-hooks', '.', code=2)
        self.assertIn('hooks.json', err)
        _, err = self.cli('chat', '--trust-hooks', '.', code=2)
        self.assertIn('hooks.json', err)
        self.assertFalse(self.server.requests)

    def test_duplicate_trust_flag_rejected(self):
        self.hooks({})
        self.cli('chat', '--trust-hooks', '.', '--trust-hooks', '.', code=2)


if __name__ == '__main__':
    unittest.main()
