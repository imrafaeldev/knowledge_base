## 1. Lint e marcadores

- [x] 1.1 Recusar `[[preencher: ...]]` com `DSL_MARCADOR_PENDENTE` (todos os caminhos) em `canvas_dsl.py`; testes em `tests/test_kg_canvas.py`
- [x] 1.2 Implementar os seis avisos editoriais com `nivel`, `caminho`, `mensagem` e `dica`, e `estrito` em `canvas_validar`; testes por aviso e do modo estrito

## 2. Geradores

- [x] 2.1 Criar `scripts/kglib/canvas_geradores.py` com `nos`, `relacoes`, `dados`, `linha-tempo-tarefa` e `modelo` (prefixo de ids, procedência, erros por caminho); cada saída validada pelo próprio `canvas_dsl` em `tests/test_kg_canvas_geradores.py`
- [x] 2.2 Expor `canvas_gerar` e `kg canvas gerar --json`; testes de MCP
- [x] 2.3 Gerar o `modelo` de um benchmark real, preencher e gravar como canvas de fixture para conferir o fluxo completo

## 3. Documentação

- [x] 3.1 Documentar geradores, marcadores e o lint em `skills/kg/canvas.md`; acrescentar à revisão da skill "valide com `estrito: true` antes de entregar"; rodar a suíte Python
