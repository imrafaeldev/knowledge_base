## 1. Motor em Python

- [x] 1.1 Em `scripts/kglib/busca.py`, escrever `CONFIG`, `radical`, a distância OSA limitada e a quebra em termos (inclusive palavras do texto original), e verificar com testes unitários os exemplos de radical do design (D3) e as distâncias 1 e 2.
- [x] 1.2 Escrever `textos_canvas(doc)`, com seções e texto geral, e verificar num teste que o texto de uma seção não aparece no texto geral e que título, descrição e tags ficam de fora.
- [x] 1.3 Escrever `corpus`, `pontuar` (expansão D4, BM25F D5, bônus, centralidade, arredondamento), `selecionar` (filtros, todos os termos primeiro, parciais, envelope, seções do canvas, links) e `buscar_tudo`, e verificar com testes de cada cenário de `specs/grafo-conhecimento/busca` (plural, prefixo, `walet`, sinônimo, apelido, parcial, filtro `natureza`, filtro `tipo` excluindo canvases).
- [x] 1.4 Escrever os trechos (D6) e verificar o cenário "Trecho com acento preservado", o corte com `…` e um texto com emoji.
- [x] 1.5 Manter `busca.buscar` como atalho só de nós sobre o motor e ajustar os chamadores internos (`grep -n "busca.buscar"`), verificando que `python3 -m unittest discover -s tests -p 'test_kg*.py'` não regride fora da busca.

## 2. Modelo: apelidos e sinônimos

- [x] 2.1 Acrescentar `apelidos` em `modelo.py` (normalização, limites, descarte do igual ao título, segredos, sem revalidar) e verificar com testes os cenários "Apelidos normalizados", "Apelido inválido" e "Acrescentar apelido sem revalidar".
- [x] 2.2 Ligar `--apelido` e `--remover-apelido` na CLI e `apelidos` e `remover_apelidos` no MCP (`kg_adicionar_no`, `kg_atualizar_no`), e verificar num teste MCP que o nó gravado traz os apelidos.
- [x] 2.3 Fazer `kg validar` verificar `sinonimos` no `schema.json` (forma, 2 a 12 termos, repetidos) e o formato de `apelidos`, verificando com testes de schema válido e inválido.

## 3. CLI, MCP e servidor

- [x] 3.1 Fazer `servico.buscar` devolver o envelope, com `--natureza` na CLI e `natureza` no `kg_buscar`, mais a saída humana com natureza, trecho, seções e "Faltando:", e verificar que `kg_buscar` pelo MCP é igual a `kg buscar --json`.
- [x] 3.2 Fazer `canvas.buscar` e `canvas_buscar` usarem o motor com `natureza=canvas`, mantendo a lista de resumos com `pontuacao`, `trecho` e `secoesCasadas`, e verificar que os testes de canvas existentes passam.
- [x] 3.3 Criar `kg canvas textos --json`, servir `/canvas/textos.json` nas duas formas de rota de `servidor.py` e gerar o arquivo em `viewer/build.sh`, verificando com teste do servidor (conteúdo igual ao da CLI, canvas novo aparece sem reiniciar) e com `bash viewer/build.sh`.

## 4. Fixture e paridade

- [x] 4.1 Reescrever `tests/fixtures/kg_busca.json` com o grafo, os apelidos, 2 ou 3 canvases no formato de `textos.json`, `sinonimos` e consultas com `esperado`, `pontuacoes`, `trechos` e `termosAusentes`, geradas pelo Python e conferidas à mão.
- [x] 4.2 Adaptar `tests/test_kg_busca.py` à fixture nova e ao envelope, e verificar que passa.
- [x] 4.3 Criar o teste de desempenho com corpus sintético de 2.000 nós e 200 canvases (< 300 ms em Python) e verificar que passa.

## 5. Motor em JS

- [x] 5.1 Espelhar o motor em `knowledge/viewer/busca.js` (`corpus`, `pontuar`, `selecionar`, `buscarTudo`, trechos sobre code points, mesma `CONFIG`) e verificar que a parte de paridade de `tests/viewer/test_viewer.mjs` passa com a fixture nova (ids, pontuações, trechos e termos ausentes).
- [x] 5.2 Acrescentar o desempenho no JS (corpus sintético, < 300 ms) em `tests/viewer/test_puras.mjs` e verificar que passa.

## 6. Visualizador do grafo

- [x] 6.1 Em `app.js`, carregar `canvas/textos.json` e montar `estado.corpus`; a busca contextual da barra lateral passa a usar o motor com `natureza: "no"`, mostra o trecho e termina com "Ver todos os resultados". Verificar que os testes de exploração e de busca contextual continuam passando.
- [x] 6.2 Na paleta (`palette.js`), buscar canvases pelo conteúdo e pelas seções, mostrar trecho e seção, abrir o canvas na seção que casou e incluir o item "Ver todos os resultados para “q”". Verificar com teste de navegador os cenários do delta `conhecimento-canvas/espaco-de-trabalho`.
- [x] 6.3 Mostrar os apelidos no inspector (`painel.js`) e verificar num teste de navegador com um nó da fixture que tem apelidos.

## 7. Página de busca

- [x] 7.1 Criar `busca.html` + `pagina-busca.js` + `pagina-busca.css` (campo, total, lista com selo, título, id, trecho destacado montado como texto e não HTML, seções do canvas, links profundos, URL e histórico, "Mais resultados"), e verificar com teste de navegador os cenários "Abrir por URL", "Voltar no navegador", "Ir para a seção certa" e "Texto com marcação".
- [x] 7.2 Fazer o cartão de destaque (condição do spec `pagina-de-busca`, vizinhos por proximidade, canvases, atalhos) e verificar os cenários "Entidade principal" e "Consulta ambígua".
- [x] 7.3 Fazer as facetas (natureza, tipo, domínio, status, tarefa), com contagens que ignoram a própria faceta, "Limpar filtros" e o aviso de parcial/vazio, e verificar os cenários "Filtrar por domínio" e "Termo ausente".
- [x] 7.4 Ligar teclado (`/`, setas, Enter), tema compartilhado, link de volta ao grafo e layout móvel (facetas atrás de "Filtros", cartão antes da lista), e verificar com teste em 360 px sem rolagem horizontal e com o cenário "Tema compartilhado".

## 8. Calibração, dados e documentação

- [x] 8.1 Criar `tests/apoio/qualidade_busca.py`, rodar sobre `data/enginex` e ajustar a `CONFIG` até que `wallet`, `wallets` e `walet` tragam `servico:enginex-wallet` em 1º e `notificacao email` não volte vazio. Registrar o top 5 de cada consulta no resumo da implementação. Se a `CONFIG` mudar, regenerar a fixture e conferir de novo.
- [x] 8.2 Propor (sem aplicar sem revisão do usuário) grupos de `sinonimos` para `data/enginex/schema.json` e acrescentar a chave vazia em `knowledge/schema.json`, verificando com `kg validar`.
- [x] 8.3 Atualizar `skills/kg/SKILL.md` (apelidos ao registrar nós, resultado misto e `natureza` no `kg_buscar`) e o `README.md` (busca, página de busca, envelope JSON), e conferir a leitura.
- [x] 8.4 Rodar a suíte completa (`python3 -m unittest discover -s tests -p 'test_kg*.py'` e `cd tests/viewer && npm test`) e `openspec validate busca-unificada --strict`, e verificar que tudo passa.
