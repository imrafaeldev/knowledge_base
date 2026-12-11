## 1. Similaridade

- [x] 1.1 Criar `scripts/kglib/similaridade.py` (vetores de radicais por campo, cosseno, bônus de slug, tipos compatíveis) com testes unitários
- [x] 1.2 Script em `tests/apoio/` que lista os pares ≥ 0.6 do enginex; revisar a amostra e ajustar limiares, registrando no PR quantos pares caem em cada faixa

## 2. Criação

- [x] 2.1 Aplicar a verificação em `modelo.adicionar_no` com `NO_PROVAVEL_DUPLICADO`, aviso intermediário e `distinto_de` gravado nos dois nós; testes dos três cenários
- [x] 2.2 Expor `distinto_de` em `kg_adicionar_no` e `kg adicionar-no --distinto-de` e testar via MCP

## 3. Leitura e manutenção

- [x] 3.1 Incluir `possiveisDuplicatas` e `fundidoEm` em `servico.mostrar`; teste que confere o grafo intacto
- [x] 3.2 Implementar `kg manutencao --duplicatas` (e o parâmetro equivalente em `kg_manutencao`) com saída ordenada; teste de CLI

## 4. Fusão

- [x] 4.1 Implementar `modelo.fundir` (arestas redirecionadas e mescladas, fontes/tags/apelidos, `substitui`, obsoleto, revalidação `alterado`) com testes dos dois cenários
- [x] 4.2 Expor `kg_fundir` e `kg fundir`, e fazer `canvas.verificar` marcar como desatualizado o canvas que cita nó fundido; testes em `tests/test_kg_canvas.py`
- [x] 4.3 Documentar na skill (o que fazer com `NO_PROVAVEL_DUPLICADO` e `possiveisDuplicatas`) e no README; rodar a suíte Python
