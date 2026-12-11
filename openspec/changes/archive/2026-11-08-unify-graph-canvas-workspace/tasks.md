## 1. Estado e dados

- [x] 1.1 `estado.js`: `c`, `perfil` e `secao` em `lerFiltros/escreverFiltros`; `app.js` carrega o índice de canvases em `estado.canvases` e monta `estado.canvasesPorNo`; verificar que URLs antigas e a suíte do grafo continuam passando

## 2. Espaço único

- [x] 2.1 `espaco.js`: abrir/fechar o canvas encaixado (`iframe` embutido), abas Inspector | Canvas, largura de leitura lembrada, URL, `postMessage`; verificar abrir pela URL e fechar sem mover nós
- [x] 2.2 Destaque dos nós do canvas (classe, forçados, legenda, Enquadrar) e foco vindo do canvas; verificar nó oculto trazido à visão e foco sem sair
- [x] 2.3 Selo de documento nos nós, contagem na dica e canvases no topo do inspector abrindo encaixados; verificar no navegador
- [x] 2.4 Seção Canvases na barra lateral (busca, filtro do nó selecionado, marca do aberto) e canvases na paleta; verificar no navegador

## 3. Leitor

- [x] 3.1 Modos `embutido` (sem cabeçalho, tipografia e tokens do grafo, interceptação de links de nós, mensagens) e `avulso` (cabeçalho com a marca do grafo); redirecionamento de `canvas.html`; verificar link antigo redirecionado
- [x] 3.2 Testes do leitor com `?avulso=1` e teste novo `test_espaco.mjs` (inclui projeto sem canvases idêntico, axe e só GET); rodar as suítes Python e do viewer

## 4. Integração

- [x] 4.1 `canvas_abrir` devolve `index.html#c=…`, README atualizado; verificar `test_kg_mcp.py`
