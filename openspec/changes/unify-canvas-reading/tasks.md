## 1. Estado de leitura e legado

- [x] 1.1 `knowledge/viewer/leitor/leitura.js`:
  - `resolver(doc, url, lembrado)` devolve `{secao, foco, indiceAberto, reescrever, continuar}` e substitui o resolvedor por `perfil`;
  - `converterPerfil` implementa a tabela de legado;
  - `montarHash` passa a escrever `foco=1`.

  Verificar em `tests/viewer/test_canvas_puras.mjs`: URL nova, URL legada (guiado, visão geral, explorar), `apresentacao.foco` e `apresentacao.perfil`, seção inválida e "continuar".
- [x] 1.2 `scripts/kglib/canvas_dsl.py`:
  - `apresentacao` aceita `foco` (booleano) e `perfil` legado, com aviso de qualidade sugerindo `foco`;
  - recusa os dois juntos.

  Verificar em `tests/test_kg_canvas_leitor.py`: aviso, recusa e documento só com `foco`.

## 2. Leitura única no leitor

- [x] 2.1 `knowledge/viewer/leitor/app.js`:
  - renderizar o documento contínuo uma vez e remover os ramos por `perfil`, o seletor de modos (`seletorPerfil`) e os chips (`navSecoes`);
  - o Foco passa a ser `data-foco` mais `hidden` nas seções, sem recriar blocos.

  Verificar que diagramas, roteiro e checklists mantêm o estado ao ligar e desligar o Foco.
- [x] 2.2 Barra do índice:
  - seção atual, "i de N", barra de progresso;
  - índice expandido com título, pergunta, lead, atual (`aria-current`) e lidas em texto;
  - botão Foco (`aria-pressed`), anterior/próxima e setas no Foco;
  - Escape e clique fora recolhem o índice.

  Verificar no navegador, inclusive que um documento sem seções não mostra a barra.
- [x] 2.3 Posição durante a rolagem:
  - o `IntersectionObserver` grava `secao` com `replaceState` (debounce de 250 ms);
  - ligar o Foco abre a seção atual e desligá-lo rola até ela;
  - a atualização ao vivo preserva seção, Foco e índice aberto;
  - embutido, envia `kg:leitura {c, secao, foco}`.

  Verificar que o histórico não cresce ao rolar.
- [x] 2.4 Progresso local (`kg-canvas:leitura:<id>`, 2 s ou fim visível) e "Continuar em <seção>", com `try/catch` no armazenamento. Verificar marcas de lidas e a oferta ao reabrir sem `secao`.
- [x] 2.5 `knowledge/viewer/canvas.css`:
  - barra do índice e índice expandido nos dois temas;
  - Foco no desktop e no compacto (anterior/próxima de 48 px fixos na base);
  - remover os estilos de `.segmentado`/`.secoes-nav` que ficarem sem uso.

  Verificar contraste AA em `test_canvas_puras.mjs` e ausência de rolagem horizontal em 320 px.

## 3. Espaço único, deep e MCP

- [x] 3.1 `knowledge/viewer/estado.js` e `espaco.js`:
  - `foco` no lugar de `perfil` em `lerFiltros`/`escreverFiltros`, com `perfil` convertido na leitura e a URL reescrita;
  - repassar `secao` e `foco` ao iframe e aceitar `foco` em `kg:leitura`;
  - o redirecionamento de `canvas.html` em `leitor/app.js` converte `perfil`.

  Verificar em `tests/viewer/test_espaco.mjs`, com links antigos e novos.
- [x] 3.2 `knowledge/viewer/leitor/deep.js`: confirmar que a navegação da coleção convive com a barra do índice e o Foco nas páginas. Verificar em `tests/viewer/test_canvas_deep.mjs`, trocando `[data-perfil=guiado]` pelo botão Foco.
- [x] 3.3 `scripts/kglib/mcp.py`: `canvas_abrir` com `foco` e `secao`, convertendo `perfil`. Verificar em `tests/test_kg_mcp.py` a URL `#c=…&secao=…&foco=1`.

## 4. Testes e documentação

- [x] 4.1 Migrar `tests/viewer/test_canvas.mjs` (teste "modos"), `test_espaco.mjs` (`perfil=guiado`), `test_movel.mjs` (chips e "modo guiado no celular") e `test_canvas_deep.mjs` para o índice e o Foco. Acrescentar testes:
  - índice expandido e lidas;
  - Foco que mantém o lugar e o estado do diagrama;
  - posição na URL sem crescer o histórico;
  - "Continuar em";
  - links e documentos legados;
  - axe com o índice aberto nos dois temas.

  Rodar `npm test` e verificar que só a falha pré-existente `3.3` permanece.
- [x] 4.2 Atualizar `skills/kg/canvas.md` (`apresentacao.foco`, `perfil` depreciado), `skills/kg/SKILL.md` se citar modos, e `README.md`. Rodar a suíte Python e verificar que passa.
