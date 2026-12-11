## 1. Camada de resposta

- [x] 1.1 Criar `scripts/kglib/resposta.py` (projeção, compacto, truncamento, etag) com testes em `tests/test_kg_resposta.py`, incluindo igualdade da resposta padrão com a atual
- [x] 1.2 Cursores opacos com assinatura do grafo e `grafoAlterado`; testes de paginação estável e com grafo alterado

## 2. Ferramentas

- [x] 2.1 Aplicar a camada em `kg_mostrar`, `kg_vizinhos`, `kg_buscar`, `canvas_obter`, `canvas_listar` e `kg_pendentes` no MCP e nas opções da CLI; testes de MCP por ferramenta
- [x] 2.2 `canvas_obter` com `secao` (uma ou várias, erro com a lista) e `se_diferente_de` em `kg_mostrar`/`canvas_obter`; testes dos cenários

## 3. Documentação

- [x] 3.1 Corrigir a skill (ler seção com `canvas_obter` + `secao`), acrescentar o padrão de leitura econômica (compacto, seção, etag antes de atualizar) e documentar no README; rodar a suíte Python
