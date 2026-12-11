## Why

O kg já marca o que cada tarefa produziu (`tarefa-<id>`), mas só como filtro: no visualizador, a seção "Tarefa" esconde o resto do grafo, e não há uma visão que conte a história da tarefa (o que se decidiu, o que se mediu, quais canvases explicam, o que ficou em aberto). Quem acompanha a IE-582 precisa abrir dez nós e quatro canvases para montar esse quadro. Os agentes, por sua vez, não têm como publicar o resultado da tarefa num PR ou ticket sem reescrevê-lo à mão.

## What Changes

- **Página da tarefa** no visualizador (`tarefa.html?t=<id>`, só leitura): cabeçalho com período (primeiro e último registro), autores e contagens; seções por tipo de conhecimento (decisões, regras e fluxos, conceitos e pesquisas), canvases da tarefa com acesso direto, itens da tarefa vencidos ou suspeitos, e o recorte do grafo da tarefa. Cada item abre no grafo ou no canvas.
- **Índice de tarefas** (`tarefa.html` sem parâmetro): todas as tarefas do projeto, da mais recente para a mais antiga, com contagens. Acessível pelo cabeçalho e pela seção "Tarefa" dos filtros.
- **Relatório em Markdown** gerado pelo kg: `kg_tarefa_relatorio` (CLI `kg tarefa relatorio <id>`) devolve um Markdown pronto para PR, ticket ou mensagem, com os mesmos blocos da página e links para o visualizador. A página oferece "Copiar Markdown" com o mesmo conteúdo, servido pelo servidor local.
- Se o grafo tiver registro de tarefas (estado aberta/encerrada e sínteses), a página e o relatório o exibem; sem registro, tudo é derivado das tags.

## Capabilities

### New Capabilities

- `grafo-conhecimento/pagina-da-tarefa`: visão consolidada e relatório em Markdown de tudo que uma tarefa produziu no kg.

### Modified Capabilities

(nenhuma)

## Impact

- Novo `scripts/kglib/relatorio_tarefa.py` (montagem dos dados e do Markdown), `scripts/kglib/servico.py`, `scripts/kglib/mcp.py`, `scripts/kg.py`.
- `scripts/kglib/servidor.py`: rotas só leitura `/tarefas.json`, `/tarefa/<id>.json` e `/tarefa/<id>.md`.
- Visualizador: nova página `knowledge/viewer/tarefa.html` + `pagina-tarefa.js`, links no cabeçalho e na seção "Tarefa" de `painel.js`; `viewer/build.sh` inclui a página.
- Testes: novo `tests/test_kg_relatorio_tarefa.py`, `tests/test_kg_servidor.py`, novo `tests/viewer/test_pagina_tarefa.mjs`.
