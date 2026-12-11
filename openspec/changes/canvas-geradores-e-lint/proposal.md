## Why

Os agentes escrevem cada canvas bloco a bloco, à mão. Para mostrar uma vizinhança do grafo, copiam títulos e resumos dos nós numa tabela; para um gráfico, digitam os números; para os 12 benchmarks `change-benchmark-testes-*`, recriaram a mesma estrutura 12 vezes. Isso gasta contexto, introduz erros de cópia e faz os documentos irmãos divergirem. Além disso, a inspeção de qualidade só olha a estrutura (itens demais, rótulos repetidos, canvas sem nós). Nada pega os erros editoriais que mais prejudicam a confiança: `procedencia: verificado` sem fonte, datas relativas ("ontem") num documento durável, termos de leitura que não aparecem no texto, marcadores esquecidos.

## What Changes

- **Geradores de blocos:** nova ferramenta `canvas_gerar` (CLI `kg canvas gerar`) que devolve blocos DSL prontos e válidos para o agente incluir no documento:
  - `nos`: tabela e cartões dos nós pedidos (título, tipo, resumo, status) com o recorte vivo do grafo;
  - `relacoes`: diagrama das relações de um nó (até 2 saltos), com as descrições das arestas como rótulos;
  - `dados`: tabela e gráfico (`barras` ou `linhas`) a partir de linhas JSON com unidade, conferindo que os valores são numéricos;
  - `linha-tempo-tarefa`: linha do tempo dos registros de uma tarefa;
  - `modelo`: o esqueleto de um canvas existente (seções e blocos com os mesmos ids, textos trocados por marcadores `[[preencher: ...]]`), para documentos irmãos.
  - Os blocos gerados levam a procedência correta (`verificado` quando vêm do grafo ou de fonte; `inferido` quando a relação é derivada).
- **Marcadores bloqueiam a gravação:** um canvas com `[[preencher: ...]]` restante é recusado com `DSL_MARCADOR_PENDENTE`, apontando cada caminho.
- **Lint editorial** (avisos na gravação e no `canvas_validar`, com `nivel: editorial`): procedência `verificado` sem fonte no canvas nem nó citado; datas relativas no texto; termos de `semantica.termos` ausentes do texto; seção sem nenhum nó ou fonte; `metrica` sem unidade ou contexto; link interno para canvas, seção ou nó inexistente.
- `canvas_validar` aceita `estrito: true`, que transforma os avisos editoriais em erros, para o agente garantir o documento antes de entregar.

## Capabilities

### New Capabilities

(nenhuma)

### Modified Capabilities

- `conhecimento-canvas/documento`: marcadores pendentes recusados e inspeção editorial com modo estrito.
- `conhecimento-canvas/integracao-agentes`: ferramenta de geração de blocos a partir do grafo, de dados e de canvases existentes.

## Impact

- Novo `scripts/kglib/canvas_geradores.py`; `scripts/kglib/canvas_dsl.py` (marcadores, lint editorial, `estrito`); `scripts/kglib/servico.py`, `scripts/kglib/mcp.py`, `scripts/kg.py`.
- `skills/kg/canvas.md` e `skills/kg/SKILL.md`: usar geradores para dados do grafo e o modo estrito antes de entregar.
- Canvases existentes podem passar a receber avisos editoriais (não bloqueiam a gravação).
- Testes: novo `tests/test_kg_canvas_geradores.py`, `tests/test_kg_canvas.py`.
