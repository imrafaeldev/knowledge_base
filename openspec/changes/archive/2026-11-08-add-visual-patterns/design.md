## Context

O núcleo (`add-canvas-core`) tem registro de tipos de bloco e de campos de topo; o leitor (`add-canvas-viewer`) tem registro de renderers. O OpenCanvas usa Dagre para o layout; aqui não há bundler nem npm em runtime, e `cytoscape` (vendorizado) desenha em `<canvas>`, o que impede alternativa textual inline e rótulos com destaque semântico.

## Goals / Non-Goals

**Goals:**
- Esquemas e regras estruturais no Python, com a mesma mensagem `codigo/caminho/dica`.
- Um único motor de layout em camadas, puro e testável no Node, usado por `diagrama`, `grafo` e pelos padrões em forma de grafo (máquina de estados, causa e efeito, árvore de decisão, fluxo de dados).
- SVG + HTML acessível, sem dependência nova.

**Non-Goals:**
- Roteiro sobre os padrões do bloco `visual` (só sobre `diagrama`, como no OpenCanvas).
- Edição de posição pelo usuário.

## Decisions

1. **Layout em camadas próprio (`leitor/layout.js`)**: camadas por caminho mais longo a partir das fontes (ciclos quebrados por DFS determinística, ordenada por id), ordenação dentro das camadas por baricentro (4 passadas alternadas, desempate pelo índice original), coordenadas por empilhamento com tamanhos medidos e arestas como curvas de Bézier entre as bordas. Alternativa: vendorizar `dagre`. Rejeitada por acrescentar uma biblioteca de 100 KB para um caso que cabe em ~200 linhas, mantendo o determinismo sob nosso controle.

2. **Medição de texto** com `canvas.measureText` na fonte do leitor, com quebra em até 3 linhas por nó; a largura mínima do nó evita que a fonte diminua.

3. **Vertical em tela estreita**: o renderer troca `LR` por `TB` quando a largura do contêiner é menor que 640 px e refaz o layout ao redimensionar (com `ResizeObserver` e debounce).

4. **Zoom e tela cheia** via `viewBox` do SVG e `requestFullscreen` (com fallback de classe CSS), sem tocar no tamanho da fonte da página.

5. **Validação de padrões** em `canvas_visuais.py` como uma tabela `padrao → (esquema, regras)`; regras compartilhadas: `refs(entidades, relacoes)`, `aciclico(...)`, `arvore(raiz, ...)`. Cada regra devolve o primeiro `ErroDSL`.

6. **Roteiro**: o estado de um passo é uma função pura `estadoNoPasso(roteiro, cena, i)` que dobra as operações desde o passo 0 (revelados, foco, estados, transferências do passo corrente, explicações). A animação só interpola a transferência do passo atual; com movimento reduzido, pula para o fim.

7. **Alvos do roteiro** `{bloco, no|aresta}`; as arestas de diagrama sem `id` recebem o id implícito `de->para`, também aceito como alvo.

## Risks / Trade-offs

- [Layout próprio pode cruzar mais arestas que o Dagre] → baricentro com várias passadas reduz cruzamentos; diagramas grandes têm limite (60 nós), e o leitor sempre oferece a lista textual.
- [SVG grande com muitas arestas] → limites do esquema (120 arestas) e desenho único, sem animação contínua em repouso.
