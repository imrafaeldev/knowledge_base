## 1. Montagem

- [x] 1.1 Criar `scripts/kglib/contexto.py` com candidatos por consulta, arquivo e tarefa, ranking combinado e forma compacta; testes de ranking e determinismo em `tests/test_kg_contexto.py`
- [x] 1.2 Preenchimento por orçamento com `omitidos` e `tokensEstimados`; teste do cenário de orçamento pequeno
- [x] 1.3 `atencao` (vencidos, suspeitos, canvases com apoio suspeito) e `lacunas` (termos e arquivos); testes

## 2. Interface

- [x] 2.1 Expor `kg_contexto` no MCP e `kg contexto` na CLI (`--consulta`, `--arquivo` repetível, `--tarefa`, `--orcamento`, `--json`); testes de MCP e de entrada vazia
- [x] 2.2 Modo de inspeção do pacote em `tests/apoio/qualidade_busca.py` e verificação manual com três consultas reais do enginex

## 3. Documentação

- [x] 3.1 Trocar o passo 1 do fluxo da skill para `kg_contexto` (com quando aprofundar) e documentar no README; rodar a suíte Python
