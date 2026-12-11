## ADDED Requirements

### Requirement: Lote atômico de escritas
O sistema SHALL aplicar um lote de até 100 operações (`criar_no`, `atualizar_no`, `ligar`, `revalidar`) numa única escrita atômica do grafo, na ordem dada. O lote MUST ser validado inteiro antes de gravar, aplicando cada operação sobre uma cópia do grafo com as mesmas regras das operações individuais (vocabulário, fontes, segredos, ciclo). Se qualquer operação falhar, nada MUST ser gravado e a resposta MUST listar todos os erros encontrados, cada um com o caminho da operação, o código e a dica. `tarefa` e `por` informados no lote MUST valer para todas as operações que não os definam.

#### Scenario: Erro na terceira operação
- **WHEN** um lote cria dois nós, liga-os e a terceira operação cita uma fonte local inexistente
- **THEN** nenhum nó nem aresta é gravado e a resposta traz o erro em `operacoes[2].fontes[0]` com o caminho resolvido

#### Scenario: Vários erros de uma vez
- **WHEN** duas operações do lote têm tipo de nó inválido
- **THEN** a resposta lista os dois erros

### Requirement: Referências locais no lote
Uma operação `criar_no` SHALL poder declarar `ref` (`$` seguido de letras, números ou hífen), e as operações seguintes do mesmo lote MUST poder usar essa referência no lugar do id em `origem`, `destino` e `id`. Uma referência usada antes de ser declarada, declarada duas vezes ou desconhecida MUST fazer o lote falhar com `LOTE_REFERENCIA_INVALIDA`. A resposta MUST trazer o mapeamento `ref → id`.

#### Scenario: Nó novo ligado no mesmo lote
- **WHEN** o lote cria `{ref: "$limite", tipo: "regra-negocio", titulo: "Limite diário de saque", ...}` e liga `servico:enginex-wallet` `aplica-regra` `$limite`
- **THEN** o nó e a aresta são gravados juntos, e a resposta mapeia `$limite` para `regra-negocio:limite-diario-de-saque`

### Requirement: Nós novos não ficam ilhados
Ao final da validação do lote, todo nó criado no lote MUST ter ao menos uma aresta não obsoleta. Caso contrário, o lote MUST falhar com `NO_ILHADO`, indicando o nó, a menos que a operação de criação declare `ilhado_permitido` com um motivo, que é registrado na nota do histórico do nó.

#### Scenario: Esqueceu de ligar
- **WHEN** um lote cria três nós e liga só dois
- **THEN** o lote falha com `NO_ILHADO` para o terceiro e nada é gravado

### Requirement: Simulação do lote
Com `simular: true`, o sistema SHALL validar o lote e devolver a mesma resposta de sucesso ou de erro que daria ao gravar, sem alterar o grafo.

#### Scenario: Conferir antes de gravar
- **WHEN** o agente envia um lote válido com `simular: true`
- **THEN** recebe os ids que seriam criados e o `graph.json` não muda
