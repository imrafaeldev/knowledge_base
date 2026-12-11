## 1. Consulta

- [x] 1.1 Criar `scripts/kglib/sobre_arquivo.py` (normalização do caminho, arquivo ou diretório, ordenação por sobreposição de linhas) com testes em `tests/test_kg_sobre_arquivo.py`
- [x] 1.2 Estado atual das fontes e `confirmar` sem gravar o grafo; teste que confere o arquivo intacto
- [x] 1.3 Expor `kg_sobre_arquivo` e `kg sobre`; testes de MCP e CLI

## 2. Hook

- [x] 2.1 Modo `kg sobre --hook` (leitura do evento, resumo de 12 linhas, deduplicação por sessão, falha silenciosa) com testes de evento de Read, Edit e entrada inválida; medir o tempo sobre `data/enginex` (< 500 ms)
- [x] 2.2 Instalar/remover/diagnosticar o hook em `instalacao.py` para o alvo `claude` (usuário e `--projeto`, backup, gerenciado, `--simular`); testes em `tests/test_kg_instalar.py`
- [ ] 2.3 Conferir numa sessão real do Claude Code que a leitura de um arquivo citado recebe o contexto e que a segunda leitura não recebe

## 3. Documentação

- [x] 3.1 Documentar a consulta, o hook e a orientação para hosts sem hook no README e na skill; rodar a suíte Python
