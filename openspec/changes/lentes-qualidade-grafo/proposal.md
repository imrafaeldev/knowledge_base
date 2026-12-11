## Why

O grafo pinta os nós sempre pelo tipo, e o status aparece só como detalhe da borda. Quem consulta não consegue ver, de relance, onde está o conhecimento frágil: 358 itens vencidos, 6 suspeitos, 62 nós sem domínio, 184 sem autor, a maioria nunca revisada. Para quem lê, a pergunta "posso confiar nesta região do grafo?" vale tanto quanto "o que é isto?". Hoje ela exige abrir nó por nó.

## What Changes

- Novo seletor **Lente** no visualizador, que troca o que a cor dos nós representa, sem alterar layout, filtros ou dados:
  - **Tipo** (atual, padrão);
  - **Confiança**: status efetivo (ativo, vencido, suspeito, obsoleto) combinado com o nível de consolidação;
  - **Idade**: dias desde a última validação, em escala sequencial;
  - **Procedência**: proporção de fontes `codigo`/`doc` verificáveis em relação a `pesquisa`/`conversa`;
  - **Autor**: agente que criou ou atualizou por último (quando a informação existe; senão, "desconhecido");
  - **Cobertura**: nós sem domínio, sem apelidos, sem canvas que os explique e ilhados ganham destaque.
- A legenda passa a descrever a lente ativa, com contagens por faixa, e clicar numa faixa filtra os nós dela.
- Em cada lente, o painel de detalhes mostra o valor do nó selecionado (ex.: "validado há 41 dias").
- A lente fica no estado da URL e é compartilhável. As cores seguem os temas e não são o único sinal: as faixas de risco têm também forma ou contorno.

## Capabilities

### New Capabilities

(nenhuma)

### Modified Capabilities

- `grafo-conhecimento/visualizador-exploracao`: lentes de cor por qualidade do conhecimento, com legenda e filtro por faixa.

## Impact

- Visualizador: novo `knowledge/viewer/lentes.js`; ajustes em `dados.js` (`colorir`), `render.js`, `ui.js` (seletor), `painel.js` (valor da lente), `estado.js` (URL), `palette.js`/`temas.js` (escalas por tema).
- Sem mudança no Python nem nos dados: tudo vem de `graph.json` e do índice de canvases já carregados; a lente "Autor" usa `origem`/histórico quando presentes.
- Testes: novo `tests/viewer/test_lentes.mjs`, `tests/viewer/test_puras.mjs` (funções de faixa), `tests/viewer/test_a11y.mjs`.
