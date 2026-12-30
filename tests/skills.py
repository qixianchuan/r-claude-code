"""Skill discovery, authorization and request boundaries. Uses only temporary roots."""
import subprocess
import unittest
import network as mock
import providers
import session


class Skills(unittest.TestCase):
    setUp = session.Session.setUp
    cli = session.Session.cli
    log = session.Session.log
    messages = session.Session.messages

    def install(self,base,name='demo',body='private body'):
        directory=base/'.rcc'/'skills'/name
        directory.mkdir(parents=True)
        (directory/'SKILL.md').write_text(
            f'---\nname: {name}\ndescription: "示例: 检查"\nallowed-tools: Shell\n---\n{body}',encoding='utf8')
        return directory

    def test_offline_catalog(self):
        self.install(self.home)
        self.install(self.root,'project-only')
        del self.env['OPENAI_API_KEY']
        out,_=self.cli('skills')
        self.assertIn('builtin:learning-driven-development',out)
        self.assertIn('user:demo\t示例: 检查',out)
        self.assertNotIn('project-only',out)
        self.assertNotIn('private body',out)
        self.assertIn('private body',self.cli('skills','demo')[0])
        self.assertIn('project:project-only',self.cli('skills','--trust-skills','.')[0])
        self.assertFalse(self.server.requests)

    def test_ambiguous(self):
        self.install(self.home)
        self.install(self.root,body='project body')
        _,err=self.cli('skill','--trust-skills','.','demo',code=2)
        self.assertIn('Ambiguous',err)
        self.assertFalse(self.server.requests)
        self.cli('skill','--trust-skills','.','project:demo','task')
        self.assertIn('project body',self.messages()[0])
        self.assertNotIn('private body',self.messages()[0])
        self.assertNotIn('tools',self.server.requests[0][2])

    def test_local_commands_and_history(self):
        self.install(self.home)
        self.cli(text='/skills\n/skills demo\n/skill demo arg 1  arg 2\nnormal\n')
        self.assertEqual(len(self.server.requests),2)
        self.assertIn('private body',self.server.requests[0][2]['messages'][0]['content'])
        self.assertIn('arg 1  arg 2',self.server.requests[0][2]['messages'][0]['content'])
        self.assertEqual(self.messages(),['/skill demo arg 1  arg 2','蓝色','normal'])
        self.assertNotIn('private body',self.log().read_text(encoding='utf8'))

    def test_resources_explicit(self):
        folder=self.install(self.home)
        refs=folder/'references'
        refs.mkdir()
        (refs/'policy.md').write_text('reference-only')
        (folder/'scripts').mkdir()
        (folder/'scripts'/'unused.py').write_text('do-not-load')
        self.cli('skill','demo','plain')
        self.assertNotIn('reference-only',self.messages()[0])
        self.cli('skill','demo','--ref','policy.md','use this')
        self.assertIn('reference-only',self.messages()[0])
        self.assertNotIn('do-not-load',self.messages()[0])
        for name in ['../policy.md','policy.py','absent.md','/etc/file.md']:
            self.cli('skill','demo','--ref',name,code=2)
        (refs/'policy.md').write_bytes(b'x'*8193)
        self.cli('skill','demo','--ref','policy.md',code=2)
        self.assertEqual(len(self.server.requests),2)

    def test_limits(self):
        self.install(self.home,'empty','')
        self.install(self.home,'large','x'*32769)
        self.install(self.home,'invalid','bad\0text')
        self.install(self.home,'mismatch').joinpath('SKILL.md').write_bytes(b'---\nname: other\ndescription: not-valid\n---\nbody')
        for name in ['empty','large','invalid','mismatch','unknown']:
            self.cli('skill',name,code=2)
        self.install(self.home,'budget','x'*5000)
        self.env['RCC_CONTEXT_TOKENS']='1024'
        self.assertIn('ContextFull',self.cli('skill','budget',code=4)[1])
        self.assertFalse(self.server.requests)

    def test_clear_revokes_trust(self):
        self.install(self.root)
        _,err=self.cli('chat','--trust-skills','.',text='/skill project:demo hello\n/clear\n/skill project:demo again\n')
        self.assertIn('Unknown skill',err)
        self.assertEqual(len(self.server.requests),1)
        self.cli('--resume',text='/skill project:demo again\n')
        self.assertEqual(len(self.server.requests),1)

    def test_switch_revokes_trust(self):
        self.install(self.root)
        _,err=self.cli('chat','--trust-skills','.',text='/model openai:different\n/skill project:demo test\n')
        self.assertIn('Unknown skill',err)
        self.assertFalse(self.server.requests)

    def test_no_edit(self):
        _,err=self.cli('chat','--root','.','--allow-edit','new.txt',text='/skill rust-review hello\n')
        self.assertIn('unavailable',err)
        self.assertFalse(self.server.requests)

    def test_junction_rejected(self):
        source=self.install(self.root)
        parent=self.home/'.rcc'/'skills'
        parent.mkdir(parents=True)
        link=parent/'demo'
        if mock.WIN:
            subprocess.run(['cmd','/c','mklink','/J',link,source],check=True,capture_output=True)
        else:
            link.symlink_to(source,target_is_directory=True)
        self.cli('skill','user:demo',code=2)
        self.assertFalse(self.server.requests)

    def test_reference_junction_rejected(self):
        link=self.install(self.home)/'references'
        (self.root/'private.md').write_text('private')
        if mock.WIN:
            subprocess.run(['cmd','/c','mklink','/J',link,self.root],check=True,capture_output=True)
        else:
            link.symlink_to(self.root,target_is_directory=True)
        self.cli('skill','demo','--ref','private.md',code=2)
        self.assertFalse(self.server.requests)

    def test_malformed_yaml_and_delayed_body(self):
        bad=self.install(self.home,'bad')/'SKILL.md'
        bad.write_bytes(b'---\nname: bad\ndescription: [private\n---\nnot a skill')
        lazy=self.install(self.home,'lazy')/'SKILL.md'
        lazy.write_bytes(b'---\nname: lazy\ndescription: lazy\n---\n\xff')
        out,err=self.cli('skills')
        self.assertNotIn('private',out+err)
        self.assertIn('user:lazy',out)
        self.assertIn('builtin:rust-review',out)
        self.cli('skills','lazy',code=2)
        self.assertFalse(self.server.requests)

    def test_scan_limit(self):
        folder=self.home/'.rcc'/'skills'
        folder.mkdir(parents=True)
        for i in range(257):
            (folder/f'{i}.tmp').touch()
        self.assertIn('256',self.cli('skills',code=2)[1])
        self.assertFalse(self.server.requests)

    def test_anthropic_builtin(self):
        self.env.update(RCC_PROVIDER='anthropic',ANTHROPIC_API_KEY=mock.KEY,
                        ANTHROPIC_MODEL='mock',ANTHROPIC_BASE_URL=self.env['OPENAI_BASE_URL'])
        self.server.responses=[(200,providers.TEXT)]
        out,_=self.cli('skill','builtin:rust-review','--ref','checklist.md','review')
        self.assertEqual(out,'你好\n')
        self.assertIn('审阅清单',self.messages()[0])
        self.assertFalse(self.folder.exists())

    def test_project_read_permissions(self):
        self.install(self.root)
        (self.root/'allowed').write_text('shared')
        self.cli('chat','--root','.','--allow-read','allowed','--trust-skills','.',text='/skill demo check\n')
        tools=self.server.requests[0][2]['tools']
        self.assertEqual([x['function']['name'] for x in tools],['Read'])
        self.assertEqual(tools[0]['function']['parameters']['properties']['file_path']['enum'],['allowed'])


if __name__=='__main__':
    unittest.main()
