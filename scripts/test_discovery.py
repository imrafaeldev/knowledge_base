"""CLI / MCP shared onboarding contract, isolated Git repositories and SQLite."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

binary = Path(sys.argv[1] if len(sys.argv)>1 else 'target/debug/kg').resolve()
with tempfile.TemporaryDirectory() as directory:
    root = Path(directory).resolve()
    allowed = root / 'allowed'
    repo = allowed / 'My_App'
    nested = repo / 'apps' / 'feature'
    nested.mkdir(parents=True)
    other = allowed / 'other' / 'My_App'
    other.mkdir(parents=True)
    outside = root / 'outside'
    outside.mkdir()
    env = dict(HOME=directory, PATH=os.environ['PATH'])
    cmd = [binary, '--database-url', 'sqlite:'+str(root / 'db')]

    def run(cwd, *args, data=None):
        return subprocess.check_output(args, cwd=cwd, env=env, text=True, input=data)

    def projects(cwd):
        request = dict(jsonrpc='2.0', id=1, method='tools/call', params=dict(name='kg_projects', arguments={}))
        return json.loads(run(cwd, *cmd, 'mcp', data=json.dumps(request)+'\n'))['result']['structuredContent']

    for path in (repo, other, outside):
        run(path, 'git', 'init', '-q')
    run(repo, 'git', '-c', 'user.name=test', '-c', 'user.email=test@example.org',
        'commit', '--allow-empty', '-qm', 'init')
    worktree = allowed / 'branch'
    run(repo, 'git', 'worktree', 'add', '-q', '-b', 'alternate', str(worktree))
    assert not projects(nested)['projects']
    env['KG_AUTO_ROOTS'] = str(allowed)
    assert not projects(outside)['projects']
    run(nested, *cmd, 'stats')
    p = projects(repo)
    assert p['defaultExists'] and len(p['projects'])==1 and p['projects'][0]['root']==str(repo)
    assert projects(worktree)['default']==p['default']==projects(nested)['default']
    q = projects(other)
    assert len(q['projects'])==2 and q['default']!=p['default']
    env['KG_PROJECT'] = p['default']
    assert projects(other)['default']==p['default']
    print('OK: opt-in, scope, nested cwd, worktree, collision, override')
