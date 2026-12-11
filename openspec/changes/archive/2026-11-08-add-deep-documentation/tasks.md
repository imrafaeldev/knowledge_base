## 1. Validação e regras

- [x] 1.1 `scripts/kglib/canvas_deep.py` com o envelope `indice` e `pagina`, limites, ids, referências internas e regras de natureza das alegações; verificar com testes de cada falha
- [x] 1.2 Fontes do índice normalizadas pelo kg e nós citados existentes; verificar hash calculado e nó inexistente
- [x] 1.3 Revisão: recusa na criação, `DEEP_REVISAO_INCOMPLETA` com a lista do que falta, registro de revisões das páginas; verificar com coleção completa e incompleta
- [x] 1.4 Estado efetivo (rascunho, revisado, revisão desatualizada) na listagem e no índice servido; verificar com página editada depois da revisão

## 2. CLI

- [x] 2.1 `kg canvas deep <indice>` em texto e JSON; verificar o relatório de uma coleção em andamento

## 3. Leitor

- [x] 3.1 `leitor/deep.js`: índice (pedido, estado, capítulos, níveis, cobertura, alegações) e página (trilha, nível, anterior/próxima, aprofundar/fundamentos, evidências por seção); verificar no navegador com a fixture de coleção
- [x] 3.2 Testes de navegador da navegação deep com axe; verificar que passam com a suíte
