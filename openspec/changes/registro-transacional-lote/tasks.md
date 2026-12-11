## 1. Motor do lote

- [x] 1.1 Criar `scripts/kglib/lote.py` com validação sobre cópia, coleta de todos os erros com caminho e gravação na mesma transação; testes de erro único e de vários erros em `tests/test_kg_lote.py`
- [x] 1.2 Referências locais (declaração, uso, erros e consequências) com testes do cenário de nó novo ligado
- [x] 1.3 Verificação de ilhas com `ilhado_permitido` e simulação; testes dos dois cenários

## 2. Interface

- [x] 2.1 Expor `kg_registrar` (segredo por operação, resposta compacta) e `kg registrar --de-json [--simular] --json`; testes de MCP e CLI

## 3. Documentação

- [x] 3.1 Atualizar o passo "ao terminar" da skill para um único `kg_registrar` com exemplo de lote e documentar no README; rodar a suíte Python
