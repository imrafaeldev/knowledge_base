## Why

Um canvas só vale se puder ser lido. O OpenCanvas tem um renderer de qualidade (composição que se adapta à largura, temas, modos de leitura Guided/Explore/Overview, destaques semânticos, checklist, atualização ao vivo) que hoje não existe no kg. O visualizador do kg já é offline, sem build e somente leitura: o leitor de canvases deve nascer com as mesmas garantias e conversar com o grafo nos dois sentidos.

## What Changes

- Nova página `canvas.html` no visualizador: **galeria** (busca, filtro por nó e tag, estado de desatualização) e **leitor** de um canvas.
- Renderização de todos os blocos do núcleo, com Markdown sanitizado, código inerte e realce de sintaxe local simples.
- **Motor de composição**: o número de colunas de cartões, métricas e grades é calculado a partir da quantidade de itens e da largura medida, evitando item órfão; `importancia`, `composicao`, `densidade` e `span` alteram o desenho sem CSS livre.
- **Temas** `grafite` (padrão, o mesmo do visualizador do grafo) e `papel`, com alternância pelo leitor e preferência lembrada.
- **Modos de leitura**: Guiado (uma seção por vez, anterior/próxima), Explorar (contínuo, padrão) e Visão geral (sumário que abre o conteúdo). O modo e a seção ficam na URL; o documento pode declarar a preferência em `apresentacao.perfil`.
- **Destaques semânticos**: `semantica.termos` marca expressões por papel didático (conceito, mecanismo, evidência, risco, conclusão), com legenda e marca que não dependem só de cor.
- **Ponte com o grafo**: o bloco `grafo` desenha o recorte vivo de nós e arestas com status; cartões e nós com `no` abrem o visualizador do grafo no nó; o inspector do grafo lista os canvases que citam o nó selecionado.
- Checklist interativo local (estado no navegador), histórico de revisões, aviso de desatualização e atualização ao vivo quando a revisão muda.
- O servidor passa a servir o índice e os documentos de canvas em rotas somente leitura.

## Capabilities

### New Capabilities
- `conhecimento-canvas/leitor`: galeria e leitura de canvases (renderização, composição, temas, modos de leitura, checklist, histórico, atualização ao vivo, acessibilidade e funcionamento offline).
- `conhecimento-canvas/destaques-semanticos`: contrato e exibição de `semantica.termos`.

### Modified Capabilities
- `grafo-conhecimento/visualizador`: o servidor ganha rotas de canvas somente leitura e o inspector do grafo passa a listar os canvases do nó. Nenhum requisito existente muda.

## Impact

- Novos arquivos em `knowledge/viewer/`: `canvas.html`, `canvas.css`, `canvas/*.js`.
- `scripts/kglib/servidor.py`: rotas `/canvas/indice.json` e `/canvas/<id>.json`; continua recusando escrita.
- `knowledge/viewer/painel.js`: seção "Canvases" no inspector, só quando houver canvas para o nó; `comandos.js`: ação "Abrir canvases".
- `scripts/kglib/canvas_dsl.py`: campos de topo `apresentacao` e `semantica`.
- Testes de navegador novos em `tests/viewer/` e testes Node das funções puras.
