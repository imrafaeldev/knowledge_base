## MODIFIED Requirements

### Requirement: Estrutura de nó
Cada nó MUST ter `id` único no formato `<tipo>:<slug-kebab-case>`, `tipo`, `titulo`, `resumo` (até 280 caracteres), `detalhes` (Markdown, opcional), `tags` (lista), `fontes` (lista, ao menos uma) e o bloco `ciclo` de metadados de ciclo de vida. O nó MAY ter `apelidos`: até 12 nomes alternativos (sinônimos, siglas, o nome em outro idioma), cada um com 2 a 80 caracteres, sem repetição ao comparar sem acentos e sem maiúsculas, e diferentes do título. O `tipo` MUST pertencer ao vocabulário definido em `knowledge/schema.json`. O vocabulário inicial é: `servico`, `modulo`, `arquivo`, `conceito`, `regra-negocio`, `fluxo`, `endpoint`, `evento`, `tabela`, `decisao`, `pesquisa`, `runbook`.

#### Scenario: Nó válido aceito
- **WHEN** um agente adiciona um nó `regra-negocio:saque-exige-kyc-aprovado` com título, resumo e uma fonte
- **THEN** o nó é gravado com o bloco `ciclo` inicializado, e a operação retorna o `id`

#### Scenario: Tipo desconhecido rejeitado
- **WHEN** um agente tenta adicionar um nó com `tipo` fora do vocabulário
- **THEN** a operação falha sem alterar o grafo e lista os tipos válidos

#### Scenario: Id duplicado
- **WHEN** um agente tenta adicionar um nó cujo `id` já existe
- **THEN** a operação falha e indica que o nó deve ser atualizado em vez de recriado

#### Scenario: Apelidos normalizados
- **WHEN** um agente adiciona um nó com os apelidos `["Carteira", "carteira", " ledger "]`
- **THEN** o nó é gravado com `apelidos: ["Carteira", "ledger"]`

#### Scenario: Apelido inválido
- **WHEN** um agente informa um apelido com 1 caractere ou mais de 12 apelidos
- **THEN** a operação falha sem alterar o grafo e explica o limite

### Requirement: Busca textual
O sistema SHALL oferecer a busca unificada definida em `grafo-conhecimento/busca`, que cobre nós (`id`, `titulo`, `apelidos`, `resumo`, `detalhes`, `tags` e as descrições das arestas) e canvases. Ela não diferencia maiúsculas de minúsculas nem acentos, ordena por relevância e aceita filtros por `natureza`, `tipo`, `tag`, `tarefa`, `repo`, `status` e `dominio`. Por padrão, a busca MUST excluir nós com status `obsoleto`.

#### Scenario: Busca sem acento encontra termo acentuado
- **WHEN** o agente busca `saque kyc`
- **THEN** o nó `regra-negocio:saque-exige-kyc-aprovado` aparece entre os resultados, com seu status de ciclo de vida

#### Scenario: Saída para agentes
- **WHEN** a busca é executada com saída JSON
- **THEN** cada resultado de natureza `no` traz `id`, `tipo`, `titulo`, `resumo`, `status` e `vencido` (booleano), além de `natureza`, `trecho` e `link`

### Requirement: Atualização e mesclagem
O sistema SHALL permitir atualizar campos de nós e arestas existentes e acrescentar fontes, tags e apelidos sem duplicá-los, além de remover tags e apelidos. Toda atualização de conteúdo MUST ser tratada como uma revalidação com resultado `alterado` (ver `grafo-conhecimento/ciclo-de-vida`). O domínio e os apelidos são classificação e não conteúdo: mudar só um deles (ou os dois) MUST NOT revalidar o nó.

#### Scenario: Acrescentar fonte
- **WHEN** um agente adiciona uma fonte já existente (mesmo repo e caminho) a um nó
- **THEN** a fonte não é duplicada, e o `hash` dela é atualizado

#### Scenario: Acrescentar apelido sem revalidar
- **WHEN** um agente atualiza um nó informando só o apelido `carteira`
- **THEN** o apelido é acrescentado aos existentes, e o bloco `ciclo` do nó não muda
