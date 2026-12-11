## Why

O espaço único (grafo + canvases) foi desenhado para desktop. Em 360 px as duas gavetas abrem juntas e cobrem o grafo, o cabeçalho espreme título e busca, as abas **Inspector | Canvas** aparecem mesmo sem canvas, e há mais de 100 alvos de toque menores que 44 px. Em celular o sistema é praticamente inutilizável.

## What Changes

- Duas faixas móveis: **xsmall** (< 480 px) e **small** (480–767 px). A partir de 768 px nada muda.
- **Grafo primeiro:** em telas móveis o grafo ocupa a tela; filtros, inspector e canvas viram **folhas** que abrem sob demanda, **uma por vez**, nunca juntas, e abrem fechadas mesmo que as preferências de desktop digam o contrário.
- **Barra inferior de navegação** (Grafo, Explorar, Detalhes e, com canvases, Canvas) com alvos de 48 px e respeito à área segura do aparelho.
- **Cabeçalho compacto:** marca em ícone, busca que abre a paleta, sem subtítulo nem contagens.
- **Faixa de prévia** ao tocar num nó: título, tipo e status, com atalhos para Detalhes e para o canvas aberto, sem abrir folha sozinha.
- **Alvos de toque** de 44 px nos controles principais (24 px no mínimo em todos), campos de 16 px (sem zoom automático do iOS) e controles do grafo acima da barra inferior.
- **Canvas em folha** de tela cheia, com retorno ao grafo; tocar num nó do canvas fecha a folha e mostra o nó no grafo, com atalho para voltar ao canvas.
- **Correção:** as abas do painel somem quando não há canvas aberto (o atributo `hidden` era anulado pelo CSS).
- **Canvas organizado para leitura:** modo compacto no leitor (cabeçalho enxuto com detalhes recolhidos, chips de seção fixos no topo, modo Guiado com anterior/próxima na base, métricas em 2 colunas), ativado pela largura do aparelho e não pela do painel.
- Sem rolagem horizontal em nenhuma largura de 320 a 767 px, em retrato e paisagem.

## Capabilities

### New Capabilities
- `grafo-conhecimento/visualizador-movel`: layout, navegação, gavetas, alvos de toque e comportamento do grafo em telas xsmall e small.

### Modified Capabilities
- `conhecimento-canvas/espaco-de-trabalho`: o canvas encaixado vira folha de tela cheia no móvel, e a navegação canvas → grafo fecha a folha.

## Impact

- `knowledge/viewer/movel.js` (novo), `index.html` (barra inferior, véu, faixa de prévia), `app.css` (regras `@media`), `espaco.js`, `render.js` (gancho de seleção), `leitor/app.js` e `canvas.css` (alvos de toque, campos).
- Teste novo `tests/viewer/test_movel.mjs`; ajuste nos testes de espaço para a correção das abas.
