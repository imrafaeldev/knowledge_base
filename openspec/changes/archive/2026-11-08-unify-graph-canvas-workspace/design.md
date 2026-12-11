## Context

O visualizador do grafo (`index.html`) tem layout em grade `--lf | 1fr | --lp`, painéis redimensionáveis lembrados no navegador, estado na URL (hash) reescrito por `escreverFiltros`, e classes de estado aplicadas por diferença no Cytoscape. O leitor de canvases (`canvas.html` + `leitor/*.js` + `canvas.css`) é uma página própria com tokens, `body`, `main`, `.selo`, `.aviso` etc. que colidem com os nomes de `app.css`.

## Goals / Non-Goals

**Goals:** um só lugar para grafo e canvases; nenhuma regressão do grafo sem canvases; reaproveitar o leitor inteiro.

**Non-Goals:** reescrever o leitor como parte do bundle do grafo; edição de canvases na interface.

## Decisions

1. **Leitor encaixado num `<iframe>` de mesma origem** (`canvas.html?embutido=1#c=…`) dentro do painel direito. Isola CSS e JS (sem colisão de classes nem de `window.KG`), reaproveita o leitor sem duplicar código e mantém a sondagem ao vivo. Alternativa: carregar os módulos do leitor na página do grafo. Rejeitada pelo volume de colisões de CSS e pelo risco às suítes do grafo.

2. **Protocolo `postMessage`** (mesma origem, conferindo `event.source` e `origin`): o leitor envia `kg:canvas` (id, título, nós citados, estado), `kg:focar` (id de nó) e `kg:leitura` (perfil, seção); o grafo envia `kg:abrir` (id, perfil, seção). No modo embutido, o leitor intercepta cliques em links `index.html#sel=` e nos nós de diagrama com `no`.

3. **Estado único na URL**: `lerFiltros/escreverFiltros` ganham `c`, `perfil` e `secao`, preservados quando o resto do estado muda. `sanearUrl` descarta `c` inexistente.

4. **Painel com abas**: o `#painel` existente ganha `#abas-painel` (só com canvas aberto) e o contêiner `#leitor` com o `iframe`. A largura de leitura usa a preferência `lpLeitura`, aplicada em `--lp` enquanto a aba Canvas está ativa; a alça de redimensionamento ajusta a largura da aba ativa. `cy.resize()` é chamado mantendo o centro, como `mudarPaineis` já faz.

5. **Destaque do canvas** como mais uma classe no `aplicarClasses` (`canvas-no`, com `outline` tracejado na cor `--est-canvas`), e os citados entram em `estado.forcados` enquanto o canvas está aberto, reaproveitando "trazido à visão".

6. **Selo de documento**: `imagemNo` ganha um segundo selo opcional no canto inferior direito (ícone `documento`), sem tirar o selo de saúde do canto superior. O índice `estado.canvasesPorNo` é montado a partir de `/canvas/indice.json` na inicialização.

7. **Redirecionamento**: `canvas.html` aberto como página de topo, sem `avulso` nem `embutido`, faz `location.replace` para `index.html` mapeando `c/perfil/secao` (e `no` vira `sel`). Os testes do leitor passam a usar `?avulso=1`.

## Risks / Trade-offs

- [`iframe` acrescenta um documento] → só existe com canvas aberto; o grafo não paga nada sem canvas.
- [Foco do teclado entre documentos] → o `iframe` tem `title`; Escape no leitor envia `kg:fechar`; o botão Fechar fica na barra do painel do grafo.
- [Links salvos de `canvas.html`] → redirecionamento preserva canvas, modo e seção.
