## Why

Com os dados reais (163 nós, 209 relações) o grafo fica poluído: toda aresta é desenhada colorida pela categoria, com tracejado de status e espessura de até 4 px, e as regiões de domínio (cascos convexos ligados por padrão) se sobrepõem quase por inteiro, porque no layout de forças os domínios se entremeiam. O agrupamento usa o cose com nós compostos, que diverge em grafos reais (grupos com dezenas de milhares de px) e abre a "Visão por domínio" numa tela vazia. A barra lateral abre 12 seções de uma vez, cada uma com sua fileira "todos/nenhum", lista tipos e relações que o projeto nem usa e termina numa legenda longa.

## What Changes

- Arestas em repouso finas, neutras e translúcidas. A cor da categoria, a espessura cheia e o tracejado de status aparecem quando a relação importa: hover no nó, vizinhança em foco, seleção, caminho e impacto. As arestas atenuadas pelo foco quase somem.
- Regiões de domínio viram camada opcional (desligada por padrão) e são desenhadas como bolhas (união dos círculos em volta dos nós), não como casco convexo. Não aparecem com agrupamento ativo.
- Agrupamento com layout de forças: cada grupo vira um bloco compacto (forças locais determinísticas só com as arestas internas) e os blocos são empacotados em fileiras, sem sobreposição. As molduras ficam discretas, com título completo, e as relações entre grupos ficam em segundo plano.
- Barra lateral: "Visão" com o essencial (sliders de repulsão em "Ajustes de layout"); cabeçalho "Filtros" com "Limpar filtros" só quando há filtro ativo; Status e Domínios abertos, demais facetas e a legenda recolhidas por padrão; resumo da seção acende quando ela filtra; "todos/nenhum" como links discretos; opções que o projeto não usa ficam ocultas.

## Capabilities

### New Capabilities

Nenhuma.

### Modified Capabilities

- `grafo-conhecimento/visualizador-exploracao`: arestas semânticas sob demanda, agrupamento em blocos sem sobreposição e sidebar compacta.

## Impact

`knowledge/viewer/render.js` (estilo e layout agrupado), `grupos.js` (funções puras `forcasLocais` e `empacotar`), `fundo.js` (regiões em bolha), `estado.js` (camadas padrão), `ui.js`, `index.html`, `app.css` e `tema.js` (token `--aresta`). Testes de navegador ajustados às novas convenções e testes puros novos. Não altera dados, URL existente nem o caráter somente leitura e offline.
