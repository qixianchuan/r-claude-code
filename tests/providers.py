"""Messages and Chat Completions contract checks, using synthetic loopback data."""
import json
import threading
import unittest
import network as mock
import session


def event(kind, **fields):
    data = json.dumps(dict(type=kind, **fields), ensure_ascii=False)
    return f'event: {kind}\r\ndata: {data}\r\n\r\n'.encode()


START = event('message_start', message=dict(role='assistant', content=[],
                                           usage=dict(input_tokens=11, output_tokens=1)))
STOP = event('message_stop')


def finish(reason):
    return (event('message_delta', delta={}, usage=dict(output_tokens=2)) +
            event('message_delta', delta=dict(stop_reason=reason), usage=dict(output_tokens=7)) + STOP)


def tool(i, name, args):
    raw = json.dumps(args)
    wire = event('content_block_start', index=i, content_block=dict(
        type='tool_use', id=f't{i}', name=name, input={}))
    for piece in [raw[:4], raw[4:]]:
        wire += event('content_block_delta', index=i, delta=dict(type='input_json_delta', partial_json=piece))
    return wire + event('content_block_stop', index=i)


TEXT = (START + event('ping') + event('content_block_start', index=0, content_block=dict(type='text',text='你')) +
        event('content_block_delta',index=0,delta=dict(type='text_delta',text='好')) +
        event('content_block_stop',index=0) + finish('end_turn'))


class Providers(unittest.TestCase):
    def setUp(self):
        session.Session.setUp(self)
        self.server.auth=[]
        self.server.release=threading.Event()
        self.addCleanup(self.server.release.set)
        self.env.update(RCC_PROVIDER='anthropic', ANTHROPIC_MODEL='claude-test',
                        ANTHROPIC_API_KEY='synthetic-only', ANTHROPIC_BASE_URL=self.env['OPENAI_BASE_URL'])
        self.server.responses=[(200,TEXT)]

    def run_cli(self,*args,text='',code=0):
        out,err=session.Session.cli(self,*args,text=text,code=code)
        for secret in ('synthetic-only',mock.KEY):
            self.assertNotIn(secret,out+err)
        return out,err

    def test_text_and_headers(self):
        self.env['ANTHROPIC_BASE_URL']=self.env['ANTHROPIC_BASE_URL'][:-3]
        out,_=self.run_cli('-p','hi')
        self.assertEqual(out,'你好\n')
        path,auth,body=self.server.requests[0]
        self.assertEqual((path,auth),('/v1/messages',None))
        self.assertEqual(self.server.auth,[('synthetic-only','2023-06-01')])
        self.assertEqual(body['model'],'claude-test')
        self.assertTrue(body['stream'])
        self.assertGreater(body['max_tokens'],0)
        self.assertEqual([t['name'] for t in body['tools']], ['Skill'])
        self.assertIn('builtin:rust-review', body['system'])
        self.assertNotIn('stream_options',body)

    def test_tool_result_grouping_usage_and_system(self):
        (self.root/'a.txt').write_text('shared')
        (self.root/'RCC.md').write_text('prefer short answers')
        wire=START+tool(0,'Read',{'file_path':'a.txt'})+tool(1,'Read',{'file_path':'other'})+finish('tool_use')
        self.server.responses.insert(0,(200,wire))
        out,_=self.run_cli('chat','--root','.','--trust-rcc','--allow-read','a.txt',text='read\n/usage\n')
        self.assertIn('reported_tokens=36 missing_requests=0',out)
        self.assertNotIn('file_path',out)
        body=self.server.requests[1][2]
        self.assertIn('system',body)
        self.assertNotIn('system',[m['role'] for m in body['messages']])
        self.assertEqual(body['tools'][0]['input_schema']['properties']['file_path']['enum'],['a.txt'])
        calls,results=body['messages'][-2:]
        self.assertEqual(calls['content'][0]['input'],{'file_path':'a.txt'})
        self.assertEqual(results['role'],'user')
        self.assertEqual([(b['tool_use_id'],b['content'],b['is_error']) for b in results['content']],
                         [('t0','shared',False),('t1','Read denied',True)])

    def test_truncated_or_wrong_stop_never_dispatches(self):
        request=tool(0,'Read',{'file_path':'a.txt'})
        for wire in [START+request,START+request+finish('end_turn'),START+finish('tool_use'),
                     START+tool(1,'Read',{'file_path':'a.txt'})+finish('tool_use'),START+STOP]:
            self.server.responses=[(200,wire)]
            before=len(self.server.requests)
            out,err=self.run_cli('-p','hi','--trace-tools',code=3)
            self.assertFalse(out)
            self.assertNotIn('tool.start',err)
            self.assertEqual(len(self.server.requests),before+1)

    def test_stream_errors(self):
        for wire,code in [(START+event('error',error=dict(message='synthetic-only')),5),
                          (START+finish('max_tokens'),4),(TEXT[:-len(STOP)],3)]:
            self.server.responses=[(200,wire)]
            self.assertFalse(self.run_cli('-p','hi',code=code)[0])

    def test_ordered_text_blocks(self):
        def block(i,s):
            return event('content_block_start',index=i,content_block=dict(type='text',text=s))+event('content_block_stop',index=i)
        wire=START+block(0,'before')+tool(1,'Read',{'file_path':'missing'})+block(2,'after')+finish('tool_use')
        self.server.responses.insert(0,(200,wire))
        self.run_cli('-p','hi')
        blocks=self.server.requests[1][2]['messages'][1]['content']
        self.assertEqual([b['type'] for b in blocks],['text','tool_use','text'])
        self.assertEqual((blocks[0]['text'],blocks[2]['text']),('before','after'))

    def test_empty_end_turn(self):
        self.server.responses=[(200,START+finish('end_turn'))]
        self.assertEqual(self.run_cli('-p','hi',code=3)[0],'')

    def test_no_new_blocks_after_message_delta(self):
        late=event('message_delta',delta={},usage={'output_tokens':3})
        self.server.responses=[(200,START+late+TEXT[len(START):])]
        self.run_cli('-p','late',code=3)

    def test_timeout(self):
        self.env['RCC_TIMEOUT_SECONDS']='1'
        for provider in ['anthropic','openai']:
            self.env['RCC_PROVIDER']=provider
            self.server.responses=[(200,None)]
            self.assertIn('timed out',self.run_cli('-p','hi',code=5)[1])
        self.assertEqual(len(self.server.requests),2)

    def test_anthropic_denies_unapproved_write(self):
        self.server.responses.insert(0,(200,START+tool(0,'Write',dict(file_path='new',content='x'))+finish('tool_use')))
        self.run_cli('-p','hi','--root','.','--share-project')
        result=self.server.requests[1][2]['messages'][-1]['content'][0]
        self.assertTrue(result['is_error'])
        self.assertFalse((self.root/'new').exists())

    def test_restore_explicit_selection(self):
        self.env['RCC_PROVIDER']='anthropic:custom'
        self.run_cli(text='first\n')
        self.server.responses=[(200,TEXT)]
        self.run_cli('--resume',text='second\n')
        body=self.server.requests[1][2]
        self.assertEqual(body['model'],'custom')
        self.assertEqual([m['content'] for m in body['messages']],['first','你好','second'])

    def test_models_offline(self):
        out,_=self.run_cli('models')
        self.assertIn('anthropic:claude-test',out)
        self.assertIn('openai:mock',out)
        self.assertIn('provider=anthropic',self.run_cli('doctor')[0])
        self.assertFalse(self.server.requests)

    def test_switch_clears_context_and_permissions(self):
        (self.root/'a.txt').write_text('shared')
        self.server.responses.append((200,mock.ANSWER))
        out,_=self.run_cli('chat','--root','.','--allow-read','a.txt',
                           text='/model\nfirst\n/model openai:other\n/model\nsecond\n')
        self.assertIn('openai:other',out)
        self.assertEqual(len(list(self.folder.glob('*.jsonl'))),2)
        path,auth,body=self.server.requests[1]
        self.assertEqual(path,'/v1/chat/completions')
        self.assertEqual(auth,'Bearer '+mock.KEY)
        self.assertEqual(self.server.auth[1],(None,None))
        self.assertEqual(body['messages'][0]['role'],'system')
        self.assertEqual([m['content'] for m in body['messages'] if m['role'] != 'system'],['second'])
        self.assertEqual([t['function']['name'] for t in body.get('tools',[])],['Skill'])
        self.assertEqual(body['model'],'other')

    def test_failed_switch_keeps_current(self):
        del self.env['OPENAI_API_KEY']
        self.server.responses.append((200,TEXT))
        _,err=self.run_cli('--no-save',text='first\n/model openai\nsecond\n')
        self.assertIn('unchanged',err)
        self.assertEqual([m['content'] for m in self.server.requests[-1][2]['messages']],['first','你好','second'])

    def test_wrong_provider_resume(self):
        self.run_cli(text='original\n')
        self.env.update(RCC_PROVIDER='openai',OPENAI_MODEL='claude-test')
        self.run_cli('--resume',text='followup\n',code=2)
        self.assertEqual(len(self.server.requests),1)

    def test_no_credential_fallback(self):
        del self.env['ANTHROPIC_API_KEY']
        self.assertIn('ANTHROPIC_API_KEY',self.run_cli('-p','hi',code=2)[1])
        self.env['RCC_PROVIDER']='unsupported'
        self.run_cli('-p','hi',code=2)
        self.assertFalse(self.server.requests)

    def test_anthropic_compact_model_summary(self):
        self.server.responses=[(200,TEXT)]*5
        self.run_cli(text='first\nsecond\nthird\n/compact model\nnext\n')
        self.assertEqual(len(self.server.requests),5)
        path,_,body=self.server.requests[3]
        self.assertEqual(path,'/v1/messages')
        self.assertNotIn('tools',body)
        self.assertEqual(body['messages'][0]['role'],'user')
        self.assertIn('Earlier conversation:',body['messages'][0]['content'])
        self.assertEqual(self.server.auth[3],('synthetic-only','2023-06-01'))
        next_body=self.server.requests[4][2]
        self.assertTrue(next_body['messages'][0]['content'].startswith('History summary (model-generated'))
        self.assertIn('second',next_body['messages'][0]['content'])


if __name__=='__main__':
    unittest.main()
