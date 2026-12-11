## Why

Boa parte do que os agentes registram no enginex são números: duração de suítes, tempo de containers, contagem de testes, antes e depois de otimizações. Hoje eles ficam soltos no Markdown de `detalhes` e copiados à mão para gráficos de 12 canvases `change-benchmark-testes-*` quase idênticos. Não dá para perguntar "como a duração da suíte da wallet evoluiu?", comparar serviços ou saber se um número de três semanas atrás ainda vale, e cada canvas novo repete a digitação, com risco de erro.

## What Changes

- **Medições como dado:** nós ganham `medicoes`, uma lista de registros com `metrica`, `alvo` (nó medido), `valor`, `unidade`, `em`, `ambiente`, `condicoes` e `fonte`.
- **Catálogo de métricas no schema** (`metricas`: id, nome, unidade, sentido "menor é melhor" ou "maior é melhor"), para que agentes diferentes usem a mesma chave e a mesma unidade.
- `kg_medir` (CLI `kg medir`) acrescenta medições a um nó; `kg_medicoes` (CLI `kg medicoes`) consulta séries por métrica, alvo, tarefa, ambiente e período, com último valor, variação em relação à medição anterior e melhor valor.
- **Gráfico vivo no canvas:** um bloco `visual` de `barras`, `linhas` ou `area` pode declarar `medicoes` (consulta) em vez de `dados` (números digitados). O leitor monta a série a partir do grafo atual, como o recorte vivo faz com os nós.
- Medições são registros históricos: não vencem nem entram no ciclo de revalidação; o nó que as contém continua com seu ciclo normal.

## Capabilities

### New Capabilities

- `grafo-conhecimento/medicoes`: registro, catálogo e consulta de medições numéricas ligadas aos nós.

### Modified Capabilities

- `conhecimento-canvas/documento`: gráficos estatísticos podem ser alimentados por uma consulta de medições do grafo.

## Impact

- `graph.json`: campo opcional `medicoes` nos nós. Schema: seção opcional `metricas`.
- `scripts/kglib/modelo.py`, novo `scripts/kglib/medicoes.py`, `scripts/kglib/servico.py`, `scripts/kglib/mcp.py`, `scripts/kg.py`, `scripts/kglib/canvas_visuais.py` (validação da consulta), `knowledge/viewer/leitor/visuais.js` e `knowledge/viewer/graficos.js` (resolução no leitor).
- Paridade Python × JS da resolução da consulta verificada por fixture, como na busca.
- Testes: novo `tests/test_kg_medicoes.py`, `tests/test_kg_canvas_graficos.py`, `tests/viewer/test_graficos.mjs`.
