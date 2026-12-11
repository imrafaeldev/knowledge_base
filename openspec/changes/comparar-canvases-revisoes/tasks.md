## 1. Instantâneos

- [x] 1.1 Guardar o instantâneo da revisão anterior em `canvas.atualizar` (sob a trava), podar para 10 e remover em `canvas.remover`; testes em `tests/test_kg_canvas.py`
- [x] 1.2 Rotas `/canvas/<id>/revisoes.json` e `/canvas/<id>/revisao/<n>.json`; testes em `tests/test_kg_servidor.py`

## 2. Diff

- [x] 2.1 Criar `scripts/kglib/canvas_diff.py` (seções, blocos, campos, palavras, campos de topo) com testes em `tests/test_kg_canvas_diff.py`
- [x] 2.2 Expor `canvas_diff` e `kg canvas diff`, e a rota `/canvas/<id>/diff.json`; testes de CLI, MCP e servidor
- [x] 2.3 Incluir o resumo do diff e os autores intermediários em `CANVAS_REVISAO_CONFLITANTE`; teste de conflito

## 3. Leitor

- [x] 3.1 Seleção de duas revisões no histórico e exibição com marcas (inserido/removido/alterado, sem depender de cor, com ARIA); teste em `tests/viewer/test_canvas_comparar.mjs`
- [x] 3.2 Comparação lado a lado (alinhamento, rolagem sincronizada, "só neste canvas", abas em tela estreita, `#comparar=` na URL); testes de desktop e celular
- [x] 3.3 Conferir no navegador a comparação de dois benchmarks reais nos dois temas

## 4. Documentação

- [x] 4.1 Documentar diff e comparação no README e na skill (usar `canvas_diff` ao resolver conflito); rodar as suítes
