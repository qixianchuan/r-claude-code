"""Skill discovery, authorization and request boundaries. Uses only temporary roots."""
import json
import subprocess
import unittest
import network as mock
import providers
import session


def skill_call(name, call_id='s1'):
    call = dict(index=0, id=call_id, type='function', function=dict(
        name='Skill', arguments=json.dumps({'name': name})))
    return mock.event(dict(tool_calls=[call]), 'tool_calls') + mock.DONE


class Skills(unittest.TestCase):
    setUp = session.Session.setUp
    cli = session.Session.cli
    log = session.Session.log
    contents = session.Session.contents
    messages = session.Session.messages

    def install(self,base,name='demo',body='private body',description='示例: 检查'):
        directory=base/'.rcc'/'skills'/name
        directory.mkdir(parents=True)
        (directory/'SKILL.md').write_text(
            f'---\nname: {name}\ndescription: "{description}"\nallowed-tools: Shell\n---\n{body}',encoding='utf8')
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
        first = self.server.requests[0][2]
        self.assertIn('builtin:rust-review', first['messages'][0]['content'])
        user = next(m['content'] for m in first['messages'] if m['role'] == 'user')
        self.assertIn('private body', user)
        self.assertIn('arg 1  arg 2', user)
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
        body=self.server.requests[0][2]
        tools=body['tools']
        self.assertEqual([x['function']['name'] for x in tools],['Read','Skill'])
        self.assertEqual(tools[0]['function']['parameters']['properties']['file_path']['enum'],['allowed'])
        self.assertIn('project:demo',body['messages'][0]['content'])
        self.assertIn('示例: 检查',body['messages'][0]['content'])


    def test_model_index_and_on_demand_expansion(self):
        self.install(self.home,'demo',body='user private body',description='用户描述: 检查')
        self.install(self.root,'project-only',body='project private body',description='项目描述: 仅信任')

        # Default agent mode indexes builtin + user skills, never an untrusted project dir,
        # and never sends a skill body before the Skill tool is called.
        self.server.responses=[(200,mock.ANSWER)]
        self.cli('-p','list')
        first=self.server.requests[-1][2]
        self.assertEqual(first['messages'][0]['role'],'system')
        system=first['messages'][0]['content']
        self.assertIn('builtin:learning-driven-development',system)
        self.assertIn('builtin:rust-review',system)
        self.assertIn('user:demo: 用户描述: 检查',system)
        self.assertNotIn('project-only',system)
        self.assertNotIn('user private body',json.dumps(first,ensure_ascii=False))
        self.assertIn('Skill',[t['function']['name'] for t in first['tools']])
        skill_schema=[t for t in first['tools'] if t['function']['name']=='Skill'][0]
        self.assertEqual(skill_schema['function']['parameters']['required'],['name'])

        # --trust-skills admits the project dir to the index; the body still arrives only
        # when the model calls Skill by name.
        self.server.responses=[(200,skill_call('project:project-only')),(200,mock.ANSWER)]
        out,_=self.cli('-p','use skill','--trust-skills','.')
        self.assertEqual(out,'蓝色\n')
        self.assertEqual(len(self.server.requests),3)
        first_call=self.server.requests[1][2]
        second_call=self.server.requests[2][2]
        index=first_call['messages'][0]['content']
        self.assertIn('project:project-only: 项目描述: 仅信任',index)
        self.assertNotIn('project private body',json.dumps(first_call,ensure_ascii=False))
        result=second_call['messages'][-1]['content']
        self.assertIn('project private body',result)
        self.assertIn('grants no additional permissions',result)

    def test_skill_ambiguity_unknown_and_invalid_body(self):
        self.install(self.home,'demo',body='user body',description='用户描述: 检查')
        self.install(self.root,'demo',body='project body',description='项目描述: 检查')

        self.server.responses=[(200,skill_call('demo')),(200,mock.ANSWER)]
        self.cli('-p','ambiguous','--trust-skills','.')
        result=self.server.requests[-1][2]['messages'][-1]['content']
        self.assertIn('Ambiguous skill; use builtin:, user: or project:',result)

        self.server.responses=[(200,skill_call('user:demo')),(200,mock.ANSWER)]
        self.cli('-p','qualified','--trust-skills','.')
        result=self.server.requests[-1][2]['messages'][-1]['content']
        self.assertIn('user body',result)
        self.assertNotIn('project body',result)

        self.server.responses=[(200,skill_call('missing')),(200,mock.ANSWER)]
        self.cli('-p','unknown')
        result=self.server.requests[-1][2]['messages'][-1]['content']
        self.assertIn('Unknown skill; run /skills to list trusted sources',result)

        lazy=self.install(self.home,'lazy',body='placeholder')
        (lazy/'SKILL.md').write_bytes(b'---\nname: lazy\ndescription: lazy\n---\n\xff')
        self.server.responses=[(200,skill_call('lazy')),(200,mock.ANSWER)]
        self.cli('-p','invalid body')
        result=self.server.requests[-1][2]['messages'][-1]['content']
        self.assertIn('Invalid skill file or metadata',result)

    def test_skill_tool_result_budget(self):
        huge=self.home/'.rcc'/'skills'/'huge'
        huge.mkdir(parents=True)
        header=b'---\nname: huge\ndescription: "d"\n---\n'
        (huge/'SKILL.md').write_bytes(header+b'x'*(32768-len(header)))
        self.server.responses=[(200,skill_call('huge')),(200,mock.ANSWER)]
        self.cli('-p','load huge')
        result=self.server.requests[-1][2]['messages'][-1]['content']
        self.assertLessEqual(len(result.encode('utf-8')),32768)
        self.assertTrue(result.endswith('[skill truncated to 32 KiB]'))

        self.install(self.home,'long',body='y'*6000)
        self.env['RCC_CONTEXT_TOKENS']='1024'
        self.server.responses=[(200,skill_call('long')),(200,mock.ANSWER)]
        self.cli('-p','load long')
        result=self.server.requests[-1][2]['messages'][-1]['content']
        self.assertIn('[tool output truncated]',result)
        self.assertLess(len(result),6000)

    def test_anthropic_model_index_and_skill_tool(self):
        self.install(self.home,'demo',body='anthropic skill body',description='用户描述: 检查')
        self.env.update(RCC_PROVIDER='anthropic',ANTHROPIC_API_KEY=mock.KEY,
                        ANTHROPIC_MODEL='mock',ANTHROPIC_BASE_URL=self.env['OPENAI_BASE_URL'])
        wire=providers.START+providers.tool(0,'Skill',{'name':'user:demo'})+providers.finish('tool_use')
        self.server.responses=[(200,wire),(200,providers.TEXT)]
        out,_=self.cli('-p','ask')
        self.assertEqual(out,'你好\n')
        first=self.server.requests[0][2]
        self.assertIn('user:demo: 用户描述: 检查',first['system'])
        self.assertIn('Skill',[t['name'] for t in first['tools']])
        second=self.server.requests[1][2]
        results=[b for b in second['messages'][-1]['content'] if b.get('type')=='tool_result']
        self.assertIn('anthropic skill body',results[-1]['content'])

    def test_model_skills_respect_edit_shell_and_clear(self):
        (self.root/'a.txt').write_text('x')
        for args,expected in [
            (['--root','.','--allow-edit','a.txt'],['Read','Edit']),
            (['--root','.','--allow-edit','a.txt','--trust-skills','.'],['Read','Edit']),
            (['--root','.','--allow-shell','--trust-skills','.'],['Shell']),
        ]:
            self.server.responses=[(200,mock.ANSWER)]
            self.cli('-p','hi',*args)
            body=self.server.requests[-1][2]
            self.assertEqual([t['function']['name'] for t in body.get('tools',[])],expected)
            self.assertNotIn('Skill',[t['function']['name'] for t in body.get('tools',[])])
            self.assertNotIn('system',[m['role'] for m in body['messages']])
        self.server.responses=[(200,mock.ANSWER)]
        self.cli('-p','hi','--root','.','--allow-shell')
        body=self.server.requests[-1][2]
        self.assertEqual([t['function']['name'] for t in body.get('tools',[])],['Shell'])
        self.assertNotIn('system',[m['role'] for m in body['messages']])

        self.install(self.root,'project-only',body='project body',description='项目描述: 仅信任')
        self.server.responses=[(200,mock.ANSWER),(200,mock.ANSWER)]
        self.cli('chat','--trust-skills','.',text='first\n/clear\nsecond\n')
        first,second=self.server.requests[-2:]
        self.assertIn('project:project-only',first[2]['messages'][0]['content'])
        self.assertNotIn('project-only',second[2]['messages'][0]['content'])
        self.assertIn('builtin:rust-review',second[2]['messages'][0]['content'])
        self.assertEqual([t['function']['name'] for t in second[2].get('tools',[])],['Skill'])
        self.assertNotIn('project body',json.dumps(second[2],ensure_ascii=False))


if __name__=='__main__':
    unittest.main()
