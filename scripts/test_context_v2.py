"""End-to-end stdio checks. Only temporary SQLite databases are used."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

binary = Path(sys.argv[1] if len(sys.argv) > 1 else 'target/debug/kg').resolve()


def encode(value):
    return json.dumps(value, ensure_ascii=False, separators=(',', ':'))


def apply_delta(previous, patch):
    assert patch['deltaFrom'] == previous['etag']
    result = {k: v for k, v in patch.items() if k not in ('deltaFrom', 'patchTokens')}
    for key in ('nodes', 'relations', 'attention'):
        result[key] = [previous[key][x] if type(x) is int else x for x in patch[key]]
    return result


def exercise(root):
    env = dict(HOME=str(root), PATH=os.environ['PATH'], KG_AGENT='tester',
               KG_PROJECT='app', KG_CONTEXT_LINKS='app=identity')
    cmd = [binary, '--database-url', 'sqlite:'+str(root / 'test.db')]
    for project in ['app', 'identity', 'private']:
        subprocess.run(cmd+['project', 'create', project, '--root', str(root)],
                       cwd=root, env=env, check=True, stdout=subprocess.PIPE)
    with subprocess.Popen(cmd+['mcp'], cwd=root, env=env, text=True,
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE) as proc:
        def call(tool, fail=False, **args):
            params = dict(name='kg_'+tool, arguments=args)
            print(encode(dict(jsonrpc='2.0', method='tools/call', id=1, params=params)),
                  file=proc.stdin, flush=True)
            reply = json.loads(proc.stdout.readline())['result']
            body = json.loads(reply['content'][0]['text'])
            assert bool(reply['isError']) == fail, (tool, body)
            return body

        source = dict(kind='conversation', reference='test')
        def node(title, summary, *tags):
            return dict(op='create_node', type='module', title=title, summary=summary,
                        sources=[source], tags=list(tags), isolatedAllowed='Independent fixture')

        for project in ['identity', 'private']:
            call('record', project=project, operations=[
                node('Router', 'Router in '+project, 'contract-login')])
        ops = [node('Router', 'Router in app', 'contract-login')]
        for i in range(8):
            ops.append(node(f'Consumer {i}', 'Consumer reads the contract.', 'clients'))
            ops.append(dict(op='link', **{'from':f'module:consumer-{i}', 'to':'module:router'},
                            type='depends-on', description='Uses the login contract.'))
        call('record', operations=ops)
        peers = call('projects', linkedOnly=True)
        assert {p['name'] for p in peers['projects']} == {'app','identity'}
        assert all(set(p)=={'name','revision'} for p in peers['projects'])
        single = call('context', group='contract-login')
        assert 'identity' not in str(single)
        joint = call('context', group='contract-login', also=['identity'], budget=1500)
        assert set(joint['projects']) == {'app','identity'}
        assert len(encode(joint).encode()) <= 6000
        assert 'in identity' in str(joint['projects']['identity'])
        assert call('context',group='contract-login',also=['identity'],budget=1500,
                    ifNoneMatch=joint['etag'])['unchanged']
        assert call('context', group='contract-login', ifNoneMatch=joint['etag']) == single
        assert 'private' not in str(joint)
        call('context', fail=True, query='Router', also=['private'])
        call('context', fail=True, project='identity', query='Router', also=['app'])
        call('context', fail=True, files=['secret'], also=['identity'])
        call('context', fail=True, query='Router', also=['identity'], budget=500)
        groups = call('health')['emergingGroups']
        group = next(g for g in groups if g['group']=='@depends-on/module:router')
        assert group['members']==8
        assert len(call('context', group=group['group'])['nodes']) == 9

        first_args = dict(group='clients', delta=True)
        old = call('context', **first_args)
        call('update_node', id='module:consumer-3', summary='Consumer validates login v2.')
        previous = root/'old.json'
        previous.write_text(encode(old))
        cli_patch = subprocess.check_output(cmd+['context','--group','clients','--previous',str(previous)],
                                            env=env, cwd=root, text=True)
        repeat = dict(first_args, ifNoneMatch=old['etag'])
        patch = call('context', **repeat)
        fresh = call('context', group='clients')
        assert apply_delta(old, patch) == fresh
        assert apply_delta(old, json.loads(cli_patch)) == fresh
        assert len(encode(patch)) < len(encode(fresh))
        call('revalidate', id='module:consumer-5', result='invalid')
        revoked = call('context', delta=True, group='clients', ifNoneMatch=fresh['etag'])
        current = call('context', group='clients')
        assert apply_delta(fresh, revoked) == current
        assert 'module:consumer-5' not in str(current['nodes'])
        assert call('context', group='clients', delta=True, ifNoneMatch='missing') == current
        assert call('context', group='clients', delta=True, ifNoneMatch=current['etag'])['unchanged']
        # The edited node's incident edge is suspect and a second node is obsolete.
        assert call('health')['emergingGroups'][0]['members']==6

        query = dict(query='Consumer')
        baseline = call('context', **query)
        last = baseline['nodes'][-1]['id']
        for _ in range(3):
            call('useful', id=last, rating='useful', reason='Verified routing', by='alice')
        assert call('context', adaptive=True, **query)['nodes'][0]['id'] != last
        call('useful', id=last, rating='useful', reason='Also verified', by='bob')
        assert call('context', adaptive=True, **query)['nodes'][0]['id'] == last
        assert call('context', **query)==baseline
        call('update_node', id=last, summary='Consumer reads a different contract.')
        assert call('context', adaptive=True, **query)['nodes'][0]['id'] != last

        call('record', operations=[node('Permit', 'The API must permit guest access.', 'policy'),
                                   node('Deny', 'The API must not permit guest access.', 'policy')])
        call('link', **{'from':'module:consumer-0','to':'module:permit'},
             type='depends-on', description='Obeys the guest policy')
        before_read = call('health')['revision']
        conflict = call('context', group='policy')
        assert not conflict['nodes'] and len(conflict['attention'])==2
        assert 'contradiction' in str(conflict['attention'])
        assert call('show', id='module:deny')['effectiveStatus']=='suspect'
        assert call('health')['contradictions']['flaggedNodes']==2
        assert call('search', query='guest')['results'][0]['quarantined']
        assert call('show', id='module:consumer-0')['effectiveStatus']=='suspect'
        assert call('show', id='module:consumer-1')['effectiveStatus']=='active'
        assert call('health')['revision']==before_read
        call('update_node', id='module:deny', summary='The API must not permit guest access in production.')
        assert len(call('context', group='policy')['nodes']) == 2

        assert call('show', id='module:deny')['effectiveStatus']=='active'
        call('metrics', action='add', id='latency', name='Latency', unit='ms', direction='lower-better')
        def measure(carrier, value, at):
            call('measure', metric='latency', node=carrier, target='module:router', value=value,
                 at=at, source=source, environment='lab')
        measure('module:permit', 8, '2026-01-01')
        measure('module:deny', 9, '2025-12-31T21:00:00-03:00')
        assert not call('measurements', metric='latency')['series']
        assert call('health')['contradictions']['measurements']==1
        call('measure', metric='latency', node='module:deny', target='module:router', value=10,
             at='2026-01-01', source=source, environment='lab', conditions={'region':'east'})
        scoped = call('measurements',metric='latency',conditions={'region':'east'})
        assert not scoped['conflicts'] and scoped['series'][0]['best']==10
        measure('module:deny', 8, '2026-01-01')
        assert call('measurements', metric='latency')['series'][0]['best']==8
        assert call('health')['contradictions']['measurements']==0
        proc.stdin.close()
        print('OK: explicit scope, isolation, groups, deltas, revocations, feedback, conflicts')
        print('single update bytes',len(encode(fresh)),len(encode(patch)))
        if '--tokens' in sys.argv:
            import tiktoken
            tokenizer=tiktoken.get_encoding('o200k_base')
            count=lambda *items: sum(len(tokenizer.encode(encode(v))) for v in items)
            print('two request/response pairs, tokens',count(dict(group='clients'),old,dict(group='clients'),fresh),
                  count(first_args,old,repeat,patch))


if __name__=='__main__':
    with tempfile.TemporaryDirectory() as directory:
        exercise(Path(directory))
