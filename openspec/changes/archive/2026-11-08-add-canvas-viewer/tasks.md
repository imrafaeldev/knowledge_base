## 1. Servidor e contrato

- [x] 1.1 Rotas `GET /canvas/indice.json` e `/canvas/<id>.json` no servidor, com 404 para id inválido ou inexistente; verificar com testes Python (inclui travessia de caminho e 405 em escrita)
- [x] 1.2 Campos de topo `apresentacao` e `semantica` no validador; verificar termo duplicado, papel inválido e patch que remove o mapa

## 2. Funções puras

- [x] 2.1 `leitor/composicao.js` com `colunas()` sem órfãos; verificar no Node (4 itens em 3 colunas → 2, largura 320 → 1)
- [x] 2.2 `leitor/leitura.js` (perfil e seção a partir da URL e do documento, anterior/próxima, sumário); verificar no Node os casos válidos e inválidos
- [x] 2.3 `leitor/semantica.js` (frase mais longa, limites de palavra, acentos, mapeamento de índices); verificar no Node

## 3. Leitor

- [x] 3.1 `canvas.html`, `canvas.css` (temas grafite e papel) e `leitor/nucleo.js`; verificar que a página carrega offline sem erros
- [x] 3.2 Renderers de todos os blocos do núcleo com fallback de tipo desconhecido; verificar com o fixture que cobre todos os tipos
- [x] 3.3 Modos Guiado, Explorar e Visão geral com URL e teclado; verificar no navegador
- [x] 3.4 Destaques no DOM com legenda e alternância; checklist local; histórico, aviso de desatualizado e atualização ao vivo; verificar no navegador
- [x] 3.5 Bloco `grafo` com status vivo e links para o grafo; verificar no navegador
- [x] 3.6 Galeria com busca, filtros por nó e tag na URL e estado vazio; verificar no navegador

## 4. Integração com o visualizador do grafo

- [x] 4.1 Seção "Canvases" no inspector, só quando houver canvas para o nó, e ação "Abrir canvases" na paleta; verificar no navegador e confirmar que a suíte existente não regride
- [x] 4.2 Testes de navegador `tests/viewer/test_canvas.mjs` e `test_canvas_puras.mjs` (render, modos, temas, axe, 320 px, zoom 200%, sem rede externa, só GET) registrados no `npm test`; verificar que passam
