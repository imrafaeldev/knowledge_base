## Context

Hoje `leitor/app.js` decide o conteúdo por `perfil` (`conteudo()` tem três ramos) e troca de modo redesenhando `#conteudo` do zero. `leitor/leitura.js` (puro) resolve `perfil` e `secao` a partir da URL e de `apresentacao.perfil`. A seção atual só é registrada no modo Guiado; em Explorar, um `IntersectionObserver` marca os chips de seção do celular (`navSecoes`), mas não grava nada. O espaço único (`espaco.js` + `estado.js`) guarda `c`, `perfil` e `secao` no hash do grafo e recebe `kg:leitura` do iframe. `canvas_dsl.py` valida `apresentacao: {perfil}`, e `canvas_abrir` (MCP) monta a URL com `perfil`.

## Goals / Non-Goals

**Goals:**
- Uma leitura só, com uma posição só (a seção atual), visível o tempo todo.
- Nenhum link ou documento existente quebra.
- O leitor no celular e o deep usam o mesmo componente de índice.

**Non-Goals:**
- Sincronizar o progresso entre aparelhos ou pessoas (fica só no navegador).
- Marcar posição dentro de uma seção (a âncora é a seção).
- Mudar o conteúdo ou a DSL das seções.

## Decisions

1. **Estado de leitura único e puro** em `leitura.js`: `{secao, foco, indiceAberto}`.
   - `resolver(doc, url, lembrado)` aplica, na ordem: URL nova, URL legada (`perfil`), `apresentacao` do documento e, por fim, padrão.
   - Devolve também `reescrever` (a URL na forma nova) e `continuar` (a seção lembrada, quando a URL não traz `secao`).
   - Funções puras: `vizinhas`, `unidades`, `converterPerfil`.
   - Alternativa: manter `perfil` por dentro e só esconder o seletor. Rejeitada porque perpetua três ramos de renderização.

2. **Renderização sem destruir a leitura**: o documento contínuo é renderizado uma vez.
   - O Foco é um atributo `data-foco` em `#conteudo` mais `hidden` nas seções que não são a atual; ligar e desligar não recria os blocos.
   - Assim os diagramas, o roteiro, as checklists e o estado das abas sobrevivem à troca, e a rolagem é ancorada na seção (`scrollIntoView` com `block: start`).
   - Alternativa: redesenhar por modo (como hoje). Rejeitada, porque é a causa da perda de posição e do "salto ao topo".

3. **Barra do índice** (`nav.indice`, fixa no topo do leitor) substitui o seletor de modos e os chips do celular. Ela contém:
   - o botão que expande o índice (`aria-expanded`), com "2 de 4 · Fluxo" e uma barra de progresso;
   - o botão Foco (`aria-pressed`);
   - quando houver, "Continuar em <seção>".

   O índice expandido é uma lista (`ol`) dentro da própria barra, com rolagem interna e no máximo 70% da altura, e fecha com Escape, com a escolha de uma seção ou com um clique fora.

4. **Posição durante a rolagem** reaproveita o `IntersectionObserver` de `observarSecoes`.
   - A seção atual é a mais alta que cruza a faixa de 25% a 35% da altura visível.
   - A URL é atualizada com `history.replaceState`, com debounce de 250 ms; o hash muda, mas o histórico não ganha entradas.
   - Embutido, o leitor envia `kg:leitura {c, secao, foco}` ao espaço.

5. **Progresso** em `localStorage` (`kg-canvas:leitura:<id>` → `{lidas: [], ultima, em}`).
   - "Lida" quer dizer atual por 2 s (temporizador reiniciado a cada troca) ou com o fim da seção visível.
   - Todas as leituras e escritas ficam em `try/catch`, como nas preferências existentes.
   - "Continuar" só aparece quando a URL não tem `secao` e `ultima` não é a primeira seção.

6. **Legado em três pontos, com a mesma tabela** `{guiado: {foco: true}, "visao-geral": {indiceAberto: true}, explorar: {}}`:
   - em `leitura.js`, para a URL e para `apresentacao.perfil`;
   - em `estado.js`/`espaco.js`, ao ler o hash do grafo (`perfil` vira `foco`, e a URL é reescrita);
   - em `canvas_dsl.py`, que aceita `perfil` com aviso e recusa `perfil` junto com `foco`.

   O redirecionamento de `canvas.html` passa a mapear `perfil` também.

7. **Espaço único**: `estado.js` troca `perfil` por `foco` em `lerFiltros`/`escreverFiltros`, aceitando `perfil` na leitura e convertendo-o. `espaco.js` repassa `secao` e `foco` ao iframe e escuta `kg:leitura` com `foco`.

8. **MCP**: o `inputSchema` de `canvas_abrir` ganha `foco: boolean`. `perfil` continua no esquema como depreciado e é convertido.

## Risks / Trade-offs

- [Conflito com `switch-to-english`, em andamento em outra sessão, que renomeia chaves da DSL, parâmetros de URL e textos do viewer] → Esta change deve ser aplicada **antes** dela, ou a `switch-to-english` deve incorporar o par `foco`/`secao` na tabela de nomes (por exemplo, `focus`/`section`). As duas mexem em `leitor/app.js`, `estado.js`, `espaco.js` e `canvas_dsl.py`; aplicar ao mesmo tempo gera conflito de edição.
- [Muitas seções escondidas no Foco mantêm o DOM inteiro] → aceitável dentro dos limites da DSL (até 24 seções e 200 blocos), e preserva o estado interativo.
- [O progresso por tempo pode marcar como lida uma seção só atravessada] → o temporizador exige 2 s como seção atual, e a marca é só uma indicação de navegação, não uma garantia.
- [Testes existentes usam `perfil` e `[data-perfil]`] → serão migrados na mesma change. Os cenários de legado ganham testes próprios para provar a conversão.

## Migration Plan

1. Implementar com a conversão de legado ativa desde o primeiro passo, de modo que links e documentos antigos nunca quebrem.
2. Sem migração de dados: `apresentacao.perfil` continua válido, só com aviso. O `data/enginex` não tem canvases hoje.
3. Rollback: reverter os arquivos do leitor, `estado.js`, `espaco.js`, `canvas_dsl.py` e `mcp.py`. URLs com `foco` seriam ignoradas por um leitor antigo (que cairia em Explorar), sem erro.
