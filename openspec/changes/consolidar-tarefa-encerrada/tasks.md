## 1. Registro

- [x] 1.1 Aceitar e validar a chave `tarefas` em `validar_grafo` (estados, datas, sínteses existentes) e o campo `consolidadoEm` nos nós; testes em `tests/test_kg_tarefas.py`
- [x] 1.2 Registrar a tarefa como `aberta` na primeira gravação de nó/canvas com `tarefa` e avisar ao gravar em tarefa encerrada; testes dos dois cenários
- [x] 1.3 Registrar as tarefas existentes na `kg manutencao` e conferir sobre `data/enginex` que as tags `tarefa-*` aparecem no registro

## 2. Dossiê

- [x] 2.1 Implementar `tarefas.dossie` (agrupamento, `referenciadoDeFora`, candidatos, canvases, fontes) com teste que confere o grafo intacto
- [x] 2.2 Expor `kg_tarefa_dossie` e `kg tarefa dossie --json`; teste de MCP

## 3. Encerramento

- [x] 3.1 Implementar `tarefas.encerrar` atômico (sínteses, redirecionamento de arestas, absorção, registro) com testes dos dois cenários
- [x] 3.2 Excluir nós com `consolidadoEm` da busca e da vizinhança padrão e redirecionar em `kg_mostrar`; testes em `tests/test_kg_busca.py`
- [x] 3.3 Expor `kg_tarefa_encerrar` e `kg tarefa encerrar --de-json`; teste de MCP

## 4. Documentação

- [x] 4.1 Acrescentar à skill o passo "ao encerrar a tarefa: dossiê → síntese → encerrar" e documentar no README; rodar a suíte Python
