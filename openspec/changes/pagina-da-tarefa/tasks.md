## 1. Dados e relatório

- [x] 1.1 Criar `scripts/kglib/relatorio_tarefa.py` com a montagem dos dados (grupos, período, autores, pendentes, recorte, registro opcional) e testes em `tests/test_kg_relatorio_tarefa.py`
- [x] 1.2 Gerar o Markdown (limites por grupo, links, sem HTML) e expor `kg tarefa relatorio` e `kg_tarefa_relatorio`; testes de CLI e MCP

## 2. Servidor

- [x] 2.1 Rotas `/tarefas.json`, `/tarefa/<id>.json` e `/tarefa/<id>.md` (raiz e por projeto), com erro para tarefa inexistente; testes em `tests/test_kg_servidor.py`

## 3. Visualizador

- [x] 3.1 Criar `tarefa.html` e `pagina-tarefa.js` (índice e página, grupos, canvases, pendentes, recorte) seguindo o padrão de `busca.html`; incluir em `viewer/build.sh` (o script copia toda a pasta `knowledge/viewer`)
- [x] 3.2 Links no cabeçalho e na seção "Tarefa" dos filtros, e "Copiar Markdown" usando a rota `.md`; testes em `tests/viewer/test_pagina_tarefa.mjs` e de acessibilidade
- [x] 3.3 Conferir no navegador a página da IE-582 com dados reais em desktop e celular, nos dois temas; sem erros de console, overflow horizontal ou violações axe graves

## 4. Documentação

- [x] 4.1 Documentar a página e o relatório no README e na skill ("ao concluir, publique `kg_tarefa_relatorio` no PR"); rodar as suítes
