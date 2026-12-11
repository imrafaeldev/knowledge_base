## Why

Os três modos de leitura do canvas (Guiado, Explorar e Visão geral) funcionam como três telas separadas:

- **A posição se perde:** trocar de modo redesenha o conteúdo do zero, volta ao topo e, de Explorar para Guiado, recomeça na primeira seção, porque a seção lida em Explorar nunca é registrada.
- **A Visão geral é um beco:** só lista títulos, não mostra onde o leitor está e sempre leva a Explorar.
- **Não há fio condutor:** cada modo tem a própria navegação, sem progresso nem continuidade.

O leitor precisa de uma única leitura, em que índice, foco e documento sejam partes da mesma experiência.

## What Changes

- **BREAKING (interface):** os três modos e o seletor Guiado | Explorar | Visão geral deixam de existir. No lugar, uma **leitura única**: o documento contínuo com um **índice** sempre à mão.
  - O índice fica numa barra fixa com a seção atual e o progresso, e se expande na lista completa de seções, com perguntas, leads, a seção atual e as já lidas. É o antigo "mapa".
  - Um botão **Foco** mostra uma seção por vez, com anterior/próxima e setas do teclado.
- **Uma posição de leitura:**
  - A seção atual é acompanhada durante a rolagem e fica na URL (`secao`).
  - Ligar e desligar o Foco, recarregar, a atualização ao vivo e o link compartilhado mantêm a mesma seção.
- **Progresso local:** as seções lidas ficam marcadas no índice, guardadas só no navegador. Ao reabrir um canvas sem seção na URL, o índice oferece **"Continuar em <seção>"**.
- **URL nova:** `#c=<id>&secao=<id>&foco=1`. **Compatibilidade sem quebra de links:**
  - `perfil=guiado` é convertido em `foco=1`.
  - `perfil=visao-geral` abre o índice expandido.
  - `perfil=explorar` vira a leitura normal.
  - A URL é reescrita na forma nova.
- **DSL:** `apresentacao.foco` (booleano) substitui `apresentacao.perfil`. O `perfil` continua aceito como legado (convertido da mesma forma), com um aviso de qualidade sugerindo `foco`.
- **No celular:** a faixa de chips de seções vira essa mesma barra de índice, e o Foco mantém anterior/próxima fixos na base.
- **Documentação deep:** a leitura única vale também para as páginas e continua independente do nível N1/N2/N3.
- **`canvas_abrir` (MCP):** aceita `foco` e `secao`; `perfil` continua aceito e é convertido.

## Capabilities

### New Capabilities
<!-- nenhuma: a mudança reorganiza capacidades existentes -->

### Modified Capabilities
- `conhecimento-canvas/leitor`:
  - Remove "Modos de leitura".
  - Acrescenta leitura única com índice, Foco, posição compartilhada, progresso com "continuar" e conversão de perfis legados.
  - A atualização ao vivo passa a preservar foco e seção.
- `conhecimento-canvas/espaco-de-trabalho`: a URL do canvas encaixado passa a usar `c`, `secao` e `foco`; os controles do leitor passam a ser índice e Foco; links antigos com `perfil` continuam funcionando.
- `grafo-conhecimento/visualizador-movel`: no celular, o canvas usa a barra de índice, no lugar dos chips, e o Foco tem a navegação na base.
- `conhecimento-canvas/documentacao-profunda`: as páginas seguem a leitura única, independente do nível.
- `conhecimento-canvas/integracao-agentes`: `canvas_abrir` aceita `foco` e `secao` e converte `perfil`.

## Impact

- **Leitor:**
  - `knowledge/viewer/leitor/leitura.js`, com a lógica pura de posição, foco e conversão de legado.
  - `knowledge/viewer/leitor/app.js`, com o índice, o Foco, a posição na URL e o progresso.
  - `knowledge/viewer/canvas.css`.
- **Espaço:** `knowledge/viewer/espaco.js` e `estado.js` (parâmetros `foco` e `secao` no lugar de `perfil`).
- **Validação e MCP:**
  - `scripts/kglib/canvas_dsl.py`: `apresentacao.foco` e aviso para `perfil`.
  - `scripts/kglib/mcp.py`: parâmetro `foco` no `canvas_abrir`.
- **Documentação:** `skills/kg/canvas.md` e `README.md`.
- **Testes:**
  - `tests/viewer/test_canvas.mjs`, `test_espaco.mjs`, `test_movel.mjs` e `test_canvas_deep.mjs`, que hoje usam `perfil` e o seletor de modos.
  - `tests/test_kg_canvas_leitor.py`.
- **Ordem com a change em andamento `switch-to-english`:** as duas mexem nos mesmos arquivos do leitor e nos nomes da DSL. Ver design.
