## Why

Um canvas é feito para ser lido fora do kg também: no PR, no ticket, no Slack, numa apresentação. Hoje o leitor exporta o documento inteiro como HTML autocontido ou SVG (`leitor/exportar.js`), comportamento que nenhum spec descreve. Faltam justamente os formatos que se colam em qualquer lugar: uma **imagem PNG** de um diagrama ou gráfico, o **Markdown** de uma seção para o corpo de um PR e uma versão para **imprimir ou salvar em PDF**. E os agentes, que publicam o resultado das tarefas, não têm como gerar nada disso sem o navegador.

## What Changes

- O menu "Exportar" do leitor passa a ter escopo (documento inteiro, seção atual ou um bloco) e formatos **HTML**, **SVG**, **PNG** (2×, fundo do tema) e **Markdown**, além de **Imprimir / PDF** com folha de estilo de impressão (seções abertas, sem controles, quebras de página entre seções).
- Cada bloco visual (diagrama, padrão visual, gráfico, recorte do grafo) ganha a ação "Exportar imagem" (PNG ou SVG) no próprio bloco.
- **Markdown gerado pelo kg:** `kg canvas exportar <id> --formato md [--secao <id>]` (MCP: `canvas_exportar`) converte a DSL em Markdown: textos, listas, tabelas e código diretamente; blocos visuais viram o equivalente textual (entidades e relações, dados do gráfico em tabela, etapas numeradas), com a procedência e um link para o canvas no visualizador. O leitor usa a mesma conversão pela rota do servidor, então o Markdown é idêntico nos dois caminhos.
- O comportamento atual (HTML e SVG do documento) fica descrito em spec.

## Capabilities

### New Capabilities

(nenhuma)

### Modified Capabilities

- `conhecimento-canvas/leitor`: exportação por escopo em HTML, SVG, PNG, Markdown e impressão, e exportação de imagem por bloco.
- `conhecimento-canvas/armazenamento`: conversão do canvas em Markdown pela CLI, MCP e servidor.

## Impact

- Novo `scripts/kglib/canvas_markdown.py`; `scripts/kglib/servico.py`, `scripts/kglib/mcp.py`, `scripts/kg.py`; rota só leitura `/canvas/<id>.md?secao=` em `scripts/kglib/servidor.py`.
- Leitor: `knowledge/viewer/leitor/exportar.js` (escopo, PNG por rasterização do SVG, Markdown pela rota), ação por bloco em `leitor/blocos.js`/`visuais.js`/`diagrama.js`, `@media print` em `canvas.css`.
- A rasterização reaproveita a técnica da exportação de vídeo (`leitor/exportar-video.js`).
- Testes: novo `tests/test_kg_canvas_markdown.py`, `tests/viewer/test_canvas_exportar.mjs`.
