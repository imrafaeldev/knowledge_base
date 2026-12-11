## Why

Canvases são reescritos por vários agentes (revisão otimista), mas só os metadados de cada revisão ficam guardados (número, data, autor e nota). Ninguém consegue ver **o que** mudou entre a revisão 3 e a 5: nem a pessoa que consulta, nem o agente que acabou de receber `CANVAS_REVISAO_CONFLITANTE` e precisa reaplicar a sua mudança sobre a de outro agente sem apagar nada. Além disso, há séries de canvases do mesmo formato (os 12 `change-benchmark-testes-*`) que pedem leitura lado a lado, hoje impossível no leitor.

## What Changes

- **Instantâneos de revisão:** cada gravação de canvas guarda o conteúdo da revisão anterior em `canvas/.revisoes/<id>/<revisao>.json`, mantendo as 10 mais recentes. Remover o canvas remove os instantâneos.
- **Diff estrutural:** `canvas_diff` (CLI `kg canvas diff <id> [--de N] [--para M]`) compara duas revisões por seção e por bloco (pelos `id`): seções e blocos adicionados, removidos, movidos e alterados; dentro de um bloco alterado, os campos que mudaram e, nos textos, as palavras inseridas e removidas. Sem parâmetros, compara a revisão atual com a anterior.
- Em `CANVAS_REVISAO_CONFLITANTE`, o erro passa a trazer o resumo do diff entre a revisão que o agente tinha e a atual.
- **No leitor (só leitura):** o histórico do canvas permite escolher duas revisões e ver o documento com as diferenças marcadas (inserido, removido, alterado).
- **Comparar dois canvases lado a lado:** `canvas.html?avulso=1#comparar=<a>,<b>` (e a ação "Comparar com..." no leitor) mostra os dois documentos em colunas, alinhando seções com o mesmo `id` ou título e rolando juntas; em telas estreitas, alterna entre os dois por abas.

## Capabilities

### New Capabilities

(nenhuma)

### Modified Capabilities

- `conhecimento-canvas/armazenamento`: guarda instantâneos de revisões e oferece diff estrutural entre revisões, também no erro de conflito.
- `conhecimento-canvas/leitor`: visualização das diferenças entre revisões e comparação lado a lado de dois canvases.

## Impact

- `scripts/kglib/canvas.py` (`criar`, `atualizar`, `remover`), novo `scripts/kglib/canvas_diff.py`, `scripts/kglib/servico.py`, `scripts/kglib/mcp.py`, `scripts/kg.py`.
- Dados: diretório versionado `data/<projeto>/canvas/.revisoes/` (até 10 arquivos por canvas). `todos()` já ignora subdiretórios (glob de topo).
- `scripts/kglib/servidor.py`: rotas só leitura `/canvas/<id>/revisoes.json` e `/canvas/<id>/revisao/<n>.json`.
- Leitor: `knowledge/viewer/leitor/app.js`, novo `leitor/diferencas.js`, `canvas.css`.
- Testes: novo `tests/test_kg_canvas_diff.py`, `tests/test_kg_canvas.py`, novo `tests/viewer/test_canvas_comparar.mjs`.
