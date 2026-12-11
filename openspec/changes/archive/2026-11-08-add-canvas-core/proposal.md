## Why

O kg guarda fatos atômicos (nós e arestas), mas o que a IA produz ao explicar algo — uma arquitetura, um fluxo, uma investigação — se perde no chat. O OpenCanvas mostrou que uma DSL JSON validada, persistida e revisável por vários agentes transforma essas explicações em artefatos duráveis. Trazer esse núcleo para o kg, ligado aos nós do grafo e às mesmas fontes com hash, faz do grafo um sistema de conhecimento para tudo que a IA faz, não só para fatos soltos.

## What Changes

- Novo artefato **canvas**: documento JSON (DSL semântica, nunca HTML/CSS/JS) persistido em `data/<projeto>/canvas/<slug>.json`, com serialização determinística e escrita atômica sob trava.
- Validação determinística antes de persistir, com erros `codigo`/`caminho`/`dica` para o agente se autocorrigir; o documento inteiro é revalidado em cada atualização e nada é gravado se falhar.
- Blocos de conteúdo: `markdown`, `cabecalho`, `destaque`, `aviso`, `lista`, `checklist`, `tabela`, `codigo`, `metrica`, `cartoes`, `etapas`, `comparacao`, `abas`, `sanfona`, `arvore`, `grade` e `grafo` (recorte vivo do kg). Seções progressivas (`secoes`), tema (`grafite`/`papel`) e propriedades semânticas de composição (`importancia`, `composicao`, `densidade`, `span`).
- Metadados do núcleo (`revisao`, datas, `criadoPor`/`atualizadoPor`, `historico`) nunca vêm do agente; atualização com **revisão otimista** (`--revisao`), recusando conflito.
- Vínculo com o grafo: `nos` (ids do kg explicados pelo canvas) com impressão do conteúdo de cada nó, e `fontes` no mesmo formato e com o mesmo hash dos nós. `kg canvas verificar` marca o canvas como **desatualizado** quando uma fonte ou um nó vinculado muda.
- Nova família de comandos `kg canvas criar|atualizar|mostrar|listar|buscar|remover|validar|verificar`, todos com `--json`. A proibição de segredos vale para canvases.
- Nenhum comando existente muda de comportamento.

## Capabilities

### New Capabilities
- `conhecimento-canvas/documento`: contrato da DSL do canvas — estrutura, blocos, seções, composição, limites e erros de validação.
- `conhecimento-canvas/armazenamento`: persistência, revisões otimistas, histórico, vínculo com nós e fontes do grafo, detecção de desatualização, busca e comandos da CLI.

### Modified Capabilities
<!-- nenhuma: o grafo, o ciclo de vida e os comandos atuais não mudam -->

## Impact

- Código novo: `scripts/kglib/canvas_dsl.py`, `scripts/kglib/canvas.py`; subcomando `canvas` em `scripts/kg.py`.
- Dados novos: `data/<projeto>/canvas/` (versionado), trava `.canvas.lock` (ignorada).
- Testes novos em `tests/test_kg_canvas*.py`; fixtures em `tests/fixtures/canvas/`.
- Sem dependências novas (Python stdlib).
