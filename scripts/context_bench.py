"""Reproducible stdio workload. Run from the checkout that built the binary."""
import json
import os
from pathlib import Path
import statistics
import subprocess
import sys
import tempfile
import time


def encode(value):
    return json.dumps(value, ensure_ascii=False, separators=(',', ':'))


def size(value):
    return len(encode(value).encode())


def run(root):
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else 'target/debug/kg').resolve()
    cmd = [binary, '--database-url', f'sqlite:{root}/bench.db', '--project', 'bench']
    opts = dict(cwd=root, text=True, env=dict(HOME=str(root), PATH=os.environ['PATH'],
                                            RUST_LOG='error', KG_AGENT='bench', KG_PROJECT='bench'))

    def cli(*args, data=None):
        p = subprocess.run(cmd + list(args), input=data, stdout=subprocess.PIPE, **opts)
        if p.returncode:
            raise RuntimeError(p.stdout[:500])

    cli('project', 'create', 'bench', '--root', str(root))
    ops = [dict(op='create_node', ref=f'$n{i}', type='module', title=f'Router component {i}',
                summary=f'Router policy {i} validates requests on route {i}.',
                sources=[dict(kind='conversation', reference=f'bench-{i}')]) for i in range(24)]
    ops += [dict(op='link', **{'from': f'$n{i}', 'to': '$n0'},
                 type='depends-on' if i == 1 else 'related-to',
                 description=f'Router {i} uses the central route for handshake and validation.')
            for i in range(1, 24)]
    cli('record', '--from-json', '-', data=encode(dict(operations=ops)))
    cli('revalidate', 'module:router-component-0', '--result', 'changed')
    with subprocess.Popen(cmd + ['mcp'], stdin=subprocess.PIPE, stdout=subprocess.PIPE, **opts) as proc:
        def rpc(method, params):
            print(encode(dict(jsonrpc='2.0', id=1, method=method, params=params)), file=proc.stdin, flush=True)
            return json.loads(proc.stdout.readline())['result']

        catalog = rpc('tools/list', {})['tools']
        tool = next(t for t in catalog if t['name'] == 'kg_context')
        args = dict(query='Router', budget=500)
        def read(params):
            wire = rpc('tools/call', dict(name='kg_context', arguments=params))
            assert not wire.get('isError'), wire
            return wire, json.loads(wire['content'][0]['text'])

        first, result = read(args)
        repeat = dict(args)
        if 'etag' in result:
            repeat['ifNoneMatch'] = result['etag']
        samples = []
        for _ in range(21):
            start = time.perf_counter_ns()
            second, again = read(repeat)
            samples.append((time.perf_counter_ns() - start) / 1e6)
        full_args = dict(args, budget=3000)
        _, full = read(full_args)
        full_repeat = dict(full_args)
        if 'etag' in full:
            full_repeat['ifNoneMatch'] = full['etag']
        _, full_again = read(full_repeat)
        skill_path = Path(sys.argv[sys.argv.index('--skill')+1] if '--skill' in sys.argv
                          else 'crates/kg-cli/assets/skill/SKILL.md')
        skill = skill_path.stat().st_size
        if '--tokens' in sys.argv:
            import tiktoken
            tokenizer = tiktoken.get_encoding('o200k_base')
            def tokens(*items):
                return sum(len(tokenizer.encode(encode(v))) for v in items)
            overhead = len(tokenizer.encode(skill_path.read_text())) + tokens(tool)
            initial = dict(full_args)
            if 'delta' in tool['inputSchema']['properties']:
                initial['delta'] = True
            _, prior = read(initial)
            cli('record', '--from-json', '-', data=encode(dict(operations=[
                dict(op='update_node', id='module:router-component-0',
                     summary='Router policy 0 validates requests on route 0 twice.')])))
            followup = dict(initial, ifNoneMatch=prior['etag'])
            _, change = read(followup)
            _, expanded = read(full_args)
            if 'delta' in initial:
                assert change['deltaFrom'] == prior['etag']
                for key in ('nodes','relations','attention'):
                    assert [prior[key][v] if type(v) is int else v for v in change[key]] == expanded[key]
            assert len(expanded['nodes']) == len(prior['nodes']) == 11
            print(dict(tokenizer=tokenizer.name, overhead=overhead,
                       stable=overhead+tokens(full_args,full,full_repeat,full_again),
                       changed=overhead+tokens(initial,prior,followup,change),
                       changed_reply=tokens(change), expanded=tokens(expanded)))
        proc.stdin.close()
        print(dict(tools=len(catalog), catalog=size(catalog), schema=size(tool), skill=skill,
                   first=size(result), reported=result['estimatedTokens'], repeat=size(again),
                   active=sum(n['status'] == 'active' for n in result['nodes']),
                   suspect_exposed=sum(n['status'] == 'suspect' for n in result['nodes']),
                   attention=len(result['attention']), edges=len(result['relations']),
                   two_reads_wire=size(first)+size(second),
                   task_bytes=skill+size(tool)+size(args)+size(repeat)+size(result)+size(again),
                   full_active=sum(n['status']=='active' for n in full['nodes']),
                   full_task_bytes=skill+size(tool)+size(full_args)+size(full_repeat)+size(full)+size(full_again),
                   median_ms=round(statistics.median(samples), 3)))
        if '--check' in sys.argv:
            assert size(result) <= 2000 and again['unchanged']
            assert result['estimatedTokens'] == (size(result) + 3) // 4
            assert len(full['nodes']) == 11 and not full['relations']
            assert full_again['unchanged']
            assert result['truncated']['attention'] > 0
            assert all(n['status']=='active' for n in result['nodes'])
            assert any(h['id']=='module:router-component-1' for h in result['attention'])
            assert all(e['from']!='module:router-component-1' for e in result['relations'])


if __name__ == '__main__':
    with tempfile.TemporaryDirectory() as directory:
        run(Path(directory))
