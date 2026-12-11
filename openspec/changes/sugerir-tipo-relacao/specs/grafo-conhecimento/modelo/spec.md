## ADDED Requirements

### Requirement: Sugestão de tipo de relação
Ao criar ou atualizar uma aresta, o sistema SHALL devolver `sugestoesTipo`: até três tipos do vocabulário, cada um com `confianca` (0 a 1) e `motivo`, calculados a partir dos tipos dos nós de origem e destino, dos verbos da descrição e da frequência dos tipos já usados no grafo para o mesmo par de tipos de nó. Quando o tipo escolhido é `relacionado-a` e há candidato com confiança ≥ 0.6, a resposta MUST incluir um aviso que nomeia o candidato. A aresta MUST ser gravada com o tipo pedido; a sugestão nunca muda o tipo sozinha.

#### Scenario: Serviço que grava em tabela
- **WHEN** um agente liga `servico:enginex-wallet` a `tabela:saldos` com tipo `relacionado-a` e descrição "o serviço grava o saldo após cada lançamento"
- **THEN** a aresta é gravada como `relacionado-a` e a resposta traz `persiste-em` como primeira sugestão, com confiança ≥ 0.6, e um aviso

#### Scenario: Tipo específico já escolhido
- **WHEN** o agente liga dois nós com `aplica-regra`
- **THEN** a resposta não traz aviso, e `sugestoesTipo` pode estar vazia

### Requirement: Sugestão de tipo na leitura
`kg_mostrar` (relações) e `kg_vizinhos` SHALL anotar com `tipoSugerido` e `confiancaSugestao` cada aresta `relacionado-a` cujo melhor candidato tenha confiança ≥ 0.6. A anotação MUST ser calculada na leitura, sem gravar o grafo.

#### Scenario: Vizinhança com relação genérica corrigível
- **WHEN** o agente pede os vizinhos de `servico:enginex-payment` e uma das arestas é `relacionado-a` para um `evento:*` com descrição "publica o evento de pagamento confirmado"
- **THEN** essa aresta vem com `tipoSugerido: publica`

### Requirement: Troca de tipo de aresta
O sistema SHALL oferecer a troca do tipo de uma aresta existente (`kg_retipar` no MCP, `kg retipar` na CLI). A aresta resultante MUST ter o id `<origem>|<novo tipo>|<destino>`, a mesma descrição, fontes, proximidade e bloco `ciclo`, com uma entrada de histórico `alterado` cuja nota registra o tipo anterior; a aresta antiga MUST deixar de existir. Se já existir uma aresta com o id resultante, a operação MUST falhar sem alterar o grafo e indicar a aresta existente.

#### Scenario: Retipar preserva o histórico
- **WHEN** o agente retipa `servico:enginex-wallet|relacionado-a|tabela:saldos` para `persiste-em`
- **THEN** existe `servico:enginex-wallet|persiste-em|tabela:saldos` com o histórico anterior mais uma entrada `alterado` com a nota "tipo: relacionado-a → persiste-em", e a aresta antiga não existe mais

#### Scenario: Colisão
- **WHEN** a aresta `...|persiste-em|...` já existe
- **THEN** a troca falha e a resposta indica o id da aresta existente
