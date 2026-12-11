## ADDED Requirements

### Requirement: Detecção de quase duplicatas na criação
Ao criar um nó, o sistema SHALL calcular a similaridade entre o nó novo e cada nó não obsoleto do mesmo tipo ou de tipo compatível, usando título, apelidos e resumo normalizados. Com similaridade ≥ 0.85, a criação MUST falhar sem alterar o grafo, com o código `NO_PROVAVEL_DUPLICADO`, os candidatos (id, título, similaridade) e a dica de atualizar o nó existente. Com similaridade entre 0.6 e 0.85, o nó MUST ser criado e a resposta MUST trazer um aviso com os candidatos. Candidatos listados em `distinto_de` na própria chamada MUST ser ignorados, e a distinção MUST ser gravada em `distintoDe` nos dois nós.

#### Scenario: Mesmo conceito com outro slug
- **WHEN** existe `conceito:pool-de-dominios` ("Pool de domínios por tenant") e um agente cria `conceito:pool-dominios-tenant` com título "Pool de domínios do tenant" e resumo equivalente
- **THEN** a criação falha com `NO_PROVAVEL_DUPLICADO`, listando `conceito:pool-de-dominios` e a dica de usar `kg_atualizar_no`

#### Scenario: Fato distinto declarado
- **WHEN** o agente repete a criação com `distinto_de: ["conceito:pool-de-dominios"]` e uma nota
- **THEN** o nó é criado e os dois nós passam a ter um ao outro em `distintoDe`

#### Scenario: Semelhança moderada
- **WHEN** a maior similaridade é 0.7
- **THEN** o nó é criado e a resposta traz um aviso com o candidato

### Requirement: Possíveis duplicatas na leitura
`kg_mostrar` de um nó SHALL incluir `possiveisDuplicatas` com os nós não obsoletos de similaridade ≥ 0.75 que não estejam em `distintoDe`, calculados na leitura sem gravar o grafo. A manutenção SHALL listar todos os pares prováveis do grafo, ordenados por similaridade.

#### Scenario: Agente lê um nó duplicado
- **WHEN** o agente mostra um nó que tem um quase gêmeo
- **THEN** a resposta traz `possiveisDuplicatas` com o gêmeo e a similaridade

### Requirement: Fusão de nós
O sistema SHALL oferecer a fusão de um nó absorvido em um nó mantido. A fusão MUST, numa única escrita atômica: redirecionar para o nó mantido as arestas do absorvido (mesclando com arestas equivalentes já existentes), mesclar fontes, tags e apelidos, acrescentar o título do absorvido aos apelidos do mantido, marcar o absorvido como `obsoleto` com `fundidoEm` e criar a aresta `substitui` do mantido para o absorvido. A fusão MUST contar como revalidação `alterado` do nó mantido. Canvases que citam o nó absorvido MUST ser marcados como desatualizados na próxima verificação, com a divergência que indica o nó mantido.

#### Scenario: Fundir dois nós
- **WHEN** o agente funde `conceito:pool-dominios-tenant` em `conceito:pool-de-dominios`
- **THEN** todas as arestas do absorvido passam ao mantido, o mantido ganha o apelido "Pool de domínios do tenant", o absorvido fica `obsoleto` com `fundidoEm: conceito:pool-de-dominios`, e `kg_mostrar` do absorvido informa o destino

#### Scenario: Fusão de nó inexistente ou obsoleto
- **WHEN** um dos dois nós não existe ou já está obsoleto
- **THEN** a fusão falha sem alterar o grafo e indica qual nó
