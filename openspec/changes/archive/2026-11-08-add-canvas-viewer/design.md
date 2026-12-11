## Context

O visualizador do grafo é um conjunto de scripts IIFE em `knowledge/viewer/` que se registram em `window.KG`, sem bundler, com `cytoscape`, `marked` e `DOMPurify` vendorizados. As funções puras (`busca.js`, `exploracao.js`, `grupos.js`) também rodam no Node para testes. Os testes de navegador sobem `kg servir` num diretório temporário (`tests/viewer/ajuda.mjs`). O tema escuro vem de tokens CSS lidos por `tema.js`.

## Goals / Non-Goals

**Goals:**
- Página separada (`canvas.html`) para não arriscar o visualizador do grafo e suas baselines visuais.
- Funções puras testáveis no Node para composição, leitura/URL e destaques.
- Mesma postura de segurança: Markdown via `marked` + `DOMPurify`, todo texto escapado, nada executado.

**Non-Goals:**
- Editor visual: o canvas é escrito pela CLI ou pelo MCP.
- Exportação para PDF/PPTX.
- Rotas novas de escrita.

## Decisions

1. **`canvas.html` + `leitor/*.js` no namespace `window.KGC`.** O diretório se chama `leitor/` (e não `canvas/`) para não colidir com as rotas `/canvas/*.json` do servidor. Módulos: `leitor/nucleo.js` (utilidades, Markdown, preferências, registro de renderers e de extensões), `leitor/composicao.js`, `leitor/semantica.js` e `leitor/leitura.js` (puros), `leitor/blocos.js` (renderers do núcleo, incluindo o recorte do kg), `leitor/galeria.js` e `leitor/app.js`. As changes seguintes acrescentam módulos que se registram em `KGC.renderers` e em `KGC.extensoes` (`topo`, `secao`, `fim`, `depois`). Alternativa: integrar ao `index.html` como um painel. Rejeitada porque o layout do grafo é um canvas em tela cheia, e uma leitura longa precisa de documento rolável.

2. **Registro de renderers por tipo** (`KGC.renderers[tipo] = fn(bloco, ctx) → HTMLElement`), com fallback "bloco não suportado". Um único ponto de despacho, como o `visualRenderers` do OpenCanvas.

3. **Composição**: `colunas(n, largura, minimo, maximo)` avalia todas as candidatas de 1 a `maximo` que cabem (`c * minimo + (c-1)*gap <= largura`) e escolhe pelo menor custo (órfão = +10, buraco na última linha = +2 por buraco, linhas = +1 cada). O resultado vira `grid-template-columns: repeat(c, minmax(0,1fr))` aplicado por um `ResizeObserver`. Alternativa: CSS `auto-fit`. Rejeitada porque deixa órfãos.

4. **Destaques**: o texto é percorrido no DOM já sanitizado (nós de texto fora de `code`, `pre`, `a`, `kbd`), com uma expressão montada a partir dos termos normalizados, em ordem decrescente de comprimento e com limites de palavra Unicode. A normalização de acentos é feita por mapa de índices, para marcar o trecho original. Alternativa: marcar no Markdown antes do parse. Rejeitada porque pode quebrar a sintaxe e marcar dentro de código.

5. **URL no hash** (`#c=…&perfil=…&secao=…`, e `#q=…&no=…&tag=…` na galeria), igual ao visualizador do grafo, para funcionar com servidor estático. Usa `history.replaceState` para mudanças de seção e `pushState` para entrar e sair de um canvas, de modo que o botão voltar retorna à galeria.

6. **Bloco `grafo`**: lê `graph.json` (já servido) e calcula o recorte no cliente (BFS pela profundidade e pelas relações pedidas). Desenha com o layout em camadas do módulo de diagramas quando disponível e, até lá, como lista agrupada de nós e relações. Os elementos são links para `index.html#sel=<id>`.

7. **Atualização ao vivo** por sondagem de `/canvas/indice.json` (leve) a cada 3 s com `document.visibilityState === "visible"`; ao detectar outra revisão, busca o documento. Alternativa: SSE. Rejeitada porque o servidor é `SimpleHTTPRequestHandler`, sem conexões longas.

8. **Temas**: tokens CSS em `canvas.css` com `[data-tema="grafite"]` e `[data-tema="papel"]`; grafite reaproveita os valores do visualizador.

9. **Inspector do grafo**: `painel.js` busca `/canvas/indice.json` uma vez, de forma preguiçosa, e só acrescenta a seção quando o nó tem canvases. Falha de rede ou 404 é ignorada em silêncio, para preservar o comportamento atual.

## Risks / Trade-offs

- [Sondagem gera requisições constantes] → só com a aba visível e a cada 3 s, com o índice pequeno; a galeria não sonda.
- [Destaque altera o DOM de Markdown sanitizado] → só envolve nós de texto em `<mark>` criados via DOM, sem `innerHTML`.
- [Testes de navegador já instáveis por timeout] → os testes novos usam um arquivo próprio e esperas por estado, não por tempo.
