"""Exercise the public CLI against a disposable graph and changing evidence."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

binary = Path(sys.argv[1] if len(sys.argv)>1 else 'target/debug/kg').resolve()
with tempfile.TemporaryDirectory() as directory:
    root = Path(directory)
    cmd = [binary, '--database-url', 'sqlite:'+str(root / 'db'), '--project', 'sample']

    def cli(*args, data=None, fails=False):
        p = subprocess.run(cmd+list(args), cwd=root, text=True, capture_output=True,
                           input=json.dumps(data), env=dict(PATH=os.environ['PATH'], HOME=directory, KG_AGENT='test'))
        assert (p.returncode != 0) == fails, (p.stdout,p.stderr)
        if fails:
            return p.stdout + p.stderr
        return json.loads(p.stdout)

    cli('project','create','sample','--root',directory)
    path = root / 'src' / 'rule'
    path.parent.mkdir()
    path.write_text('header\nrule one\n')
    ops = [dict(op='create_node', ref='$rule', type='module', title='Rule', summary='Sensitive old claim',
                sources=[dict(kind='code', repo='workspace', path='src/rule', lines=[2,2])],
                tags=['architecture','auth']),
           dict(op='create_node', ref='$api', type='module', title='API', summary='Calls rule',
                sources=[dict(kind='conversation', reference='fixture')], tags=['architecture']),
           dict(op='link', **{'from':'$api','to':'$rule'}, type='depends-on', description='Dependent claim')]
    cli('record','--from-json','-', data=dict(operations=ops))
    args = ('context','--file','workspace/src/rule','--group','architecture')
    before = cli(*args)
    assert len(before['nodes'])==1 and len(before['relations'])==1
    cli('record','--from-json','-',data=dict(operations=[dict(op='update_node',id='module:rule', tags=['extra'])]))
    assert cli('show','module:rule')['cycle']['reviews']==0
    assert len(cli('context','--group','architecture/auth')['nodes'])==1
    assert len(cli('context','--group','architecture')['nodes'])==2
    path.write_text('new header\nheader\nrule one\n')
    assert len(cli(*args)['nodes'])==1
    cli('revalidate','module:rule','--result','unchanged')
    assert cli('show','module:rule')['sources'][0]['lines']==[3,3]
    path.write_text('new header\nheader\nrule two\n')
    revision=cli('health')['revision']
    changed=cli(*args,'--if-none-match',before['etag'],'--query','API')
    assert not changed['nodes'] and not changed['relations']
    assert {a['id'] for a in changed['attention']} >= {'module:api','module:rule'}
    assert 'Sensitive old claim' not in str(changed)
    assert cli('health')['revision']==revision
    path.unlink()
    assert 'removed' in str(cli(*args)['attention'])
    cli('maintenance')
    assert cli('health')['review']['suspect']==2
    assert 'SOURCE_UNVERIFIABLE' in str(cli('revalidate','module:rule','--result','unchanged',fails=True))
    assert cli('health')['review']['suspect']==2
    path.write_text('new header\nheader\nrule one\n')
    cli('revalidate','module:rule','--result','unchanged')
    assert cli('health')['review']['suspect']==0
    health = cli('health')
    assert health['evidence']['withLocalHash']==1
    cli('record','--from-json','-',data=dict(operations=[dict(op='update_node',id='module:api',
        sources=[dict(kind='conversation',reference='fixture')])]))
    assert cli('health')['revision']==health['revision']
    print('OK: tags, groups, movement, change, selective quarantine, removal, recovery')
