## 1. Faixas

- [x] 1.1 Criar `knowledge/viewer/lentes.js` com as funções de faixa das seis lentes e testes em `tests/viewer/test_puras.mjs`
- [x] 1.2 Escalas por tema (tokens `--lente-*` em `app.css`/`tema.js`; ver design.md) e teste de contraste mínimo para os oito temas

## 2. Interface

- [x] 2.1 Seletor de lente (na seção Visão; ver design.md), `colorir()` delegando às faixas e contorno de risco em `render.js`; teste em `tests/viewer/test_lentes.mjs` que confere posições inalteradas ao trocar de lente
- [x] 2.2 Legenda da lente com contagens e filtro por faixa integrado aos filtros ativos; valor da lente no painel de detalhes; testes de interação
- [x] 2.3 Lente e faixa no estado da URL; teste de abertura por URL
- [x] 2.4 Rodar `tests/viewer/test_a11y.mjs` e conferir no navegador as seis lentes com o grafo do enginex em desktop e celular

## 3. Documentação

- [x] 3.1 Documentar as lentes no README; rodar a suíte do visualizador
