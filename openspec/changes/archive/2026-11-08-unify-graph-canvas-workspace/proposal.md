## Why

O grafo e os canvases parecem dois produtos colados: identidades e cabeçalhos diferentes, buscas separadas, canvases escondidos no fim do inspector, e abrir um canvas troca de página inteira, perdendo o grafo de vista. O conhecimento é um só (os canvases explicam nós do grafo), então a interface também deve ser.

## What Changes

- **Espaço único** em `index.html`: abrir um canvas o encaixa num painel ao lado do grafo (abas **Inspector | Canvas** no painel direito, mais largo durante a leitura, redimensionável). O canvas fica na URL (`c`, `perfil`, `secao`) junto com o estado do grafo.
- **O grafo destaca o canvas aberto**: os nós citados ganham um anel próprio, os ocultos pelos filtros são trazidos à visão e "Enquadrar" ajusta a visão a eles, sem mover nós.
- **Navegar sem sair**: clicar num nó dentro do canvas seleciona e foca o nó no grafo, com o canvas aberto.
- **Nós com canvas marcados** no desenho (selo de documento), na dica e no topo do inspector, que abre o canvas no painel.
- **Canvases na barra lateral**: seção com busca e estado, que só aparece quando o projeto tem canvases.
- **Busca unificada**: a paleta (`Ctrl+K`) acha nós e canvases.
- **Uma identidade**: o leitor encaixado não tem cabeçalho próprio e usa a tipografia e os tokens do grafo. **BREAKING (URL):** `canvas.html` aberto diretamente redireciona para o espaço único, preservando canvas, modo e seção; `canvas.html?avulso=1` mantém a leitura isolada (impressão e compartilhamento).
- Sem canvases no projeto, o visualizador do grafo continua idêntico.

## Capabilities

### New Capabilities
- `conhecimento-canvas/espaco-de-trabalho`: grafo e canvases como um único espaço (painel encaixado, destaque recíproco, navegação sem sair, busca e barra lateral unificadas, identidade única).

### Modified Capabilities
- `conhecimento-canvas/leitor`: a galeria passa a viver no espaço único (barra lateral) e os links de nós focam o grafo no lugar, sem trocar de página.
- `grafo-conhecimento/visualizador`: a seção de canvases do inspector abre o canvas no painel encaixado.
- `conhecimento-canvas/integracao-agentes`: `canvas_abrir` devolve a URL do espaço único (`index.html#c=…`).

## Impact

- `knowledge/viewer/index.html`, `app.css`, `estado.js` (URL), `painel.js`, `render.js` (classes e selo), `palette.js`, `ui.js`; módulo novo `knowledge/viewer/espaco.js`.
- `knowledge/viewer/leitor/app.js` e `canvas.css` (modos `embutido` e `avulso`, redirecionamento).
- Testes de navegador: `test_canvas*.mjs` usam `?avulso=1`; teste novo `test_espaco.mjs`.
