## 1. Diário

- [x] 1.1 Criar `scripts/kglib/diario.py` (acréscimo com fsync, arquivos mensais, leitura por período e filtros) com testes em `tests/test_kg_diario.py`
- [x] 1.2 Registrar eventos em todas as escritas de `servico.py`, `canvas.py` e na manutenção, só após sucesso; testes dos cenários de criação, recusa e lote

## 2. Consulta

- [x] 2.1 Implementar o resumo (contagens, itens distintos, `removido`) e os comandos `kg mudancas` e `kg_mudancas`; testes de CLI e MCP
- [x] 2.2 Rota `GET /diario.json` (raiz e por projeto) no servidor; teste em `tests/test_kg_servidor.py` incluindo recusa de POST

## 3. Visualizador

- [x] 3.1 Criar `knowledge/viewer/mudancas.js` (busca da rota, agrupamento por dia) e o controle de período no cabeçalho, com estado na URL; teste em `tests/viewer/test_mudancas.mjs`
- [x] 3.2 Marcar nós por operação e atenuar o resto em `render.js`; painel de eventos com foco ao clicar; testes de interação e de acessibilidade (`test_a11y.mjs`)
- [x] 3.3 Conferir no navegador, em desktop e celular e nos dois temas, um fixture com eventos de três operações

## 4. Documentação

- [x] 4.1 Documentar o diário, `kg mudancas` e o modo Mudanças no README; acrescentar à skill "ao começar, veja `kg_mudancas --desde` da sua última sessão"; rodar as suítes
