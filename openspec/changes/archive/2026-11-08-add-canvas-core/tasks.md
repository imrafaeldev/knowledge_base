## 1. DSL

- [x] 1.1 Criar `scripts/kglib/canvas_dsl.py` com `ErroDSL`, regras declarativas, registro de tipos de bloco e de campos de topo; verificar com teste de documento mínimo válido e de campo desconhecido
- [x] 1.2 Declarar os 17 tipos de bloco, seções, composição e limites (bytes, profundidade, blocos, itens); verificar com testes de cada tipo, tabela irregular, limite excedido e NaN
- [x] 1.3 Unicidade de ids (blocos globais, seções, abas, itens) e recusa de metadados do sistema; verificar com teste de id duplicado em filho e de `revisao` enviada
- [x] 1.4 Detecção de segredos com caminho e sem valor; inspeção de qualidade (avisos); verificar com testes

## 2. Armazenamento

- [x] 2.1 Criar `scripts/kglib/canvas.py`: caminhos, serialização determinística, trava, criar/obter/listar/remover; verificar ida e volta byte a byte
- [x] 2.2 Atualização por patch com revisão otimista, revalidação inteira e no-op sem avanço; verificar conflito e patch inválido sem escrita
- [x] 2.3 Vínculo com nós (existência e impressão), fontes com hash e `verificar` (desatualizado, relocalização); verificar com nó alterado, nó removido e fonte alterada
- [x] 2.4 Busca textual com a normalização do grafo; verificar termos sem acento

## 3. CLI

- [x] 3.1 Subcomando `kg canvas` com `criar|atualizar|mostrar|listar|buscar|remover|validar|verificar`, `--json` e erros JSON; verificar com testes de ponta a ponta via subprocess
- [x] 3.2 Rodapé de canvases em `kg mostrar` e campo `canvases` no JSON; verificar que a saída sem canvases é idêntica
- [x] 3.3 Ignorar `.canvas.lock` no `.gitignore` e documentar no README; rodar a suíte Python inteira e verificar que os 71 testes anteriores continuam passando
