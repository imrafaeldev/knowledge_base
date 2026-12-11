## 1. Markdown

- [x] 1.1 Criar `scripts/kglib/canvas_markdown.py` com conversores por tipo de bloco, equivalente textual dos visuais, fontes e nós; teste que cobre todos os tipos registrados em `tests/test_kg_canvas_markdown.py`
- [x] 1.2 Expor `kg canvas exportar --formato md [--secao]`, `canvas_exportar` e a rota `/canvas/<id>.md`; testes de CLI, MCP e servidor (seção inexistente)

## 2. Leitor

- [x] 2.1 Escopo (documento/seção/bloco) e formatos png e md no menu de `exportar.js`; testes em `tests/viewer/test_canvas_exportar.mjs`, incluindo igualdade do md com a rota
- [x] 2.2 Ação "Exportar imagem" em diagramas, padrões visuais, gráficos e recorte do grafo; teste de PNG de um bloco
- [x] 2.3 Folha de impressão e ação "Imprimir / PDF"; teste com `page.emulateMedia({ media: "print" })`
- [x] 2.4 Conferir no navegador PNG de seção e de bloco nos dois temas e a pré-visualização de impressão

## 3. Documentação

- [x] 3.1 Documentar a exportação no README e na skill ("para publicar fora do kg, use `canvas_exportar` em md"); rodar as suítes
