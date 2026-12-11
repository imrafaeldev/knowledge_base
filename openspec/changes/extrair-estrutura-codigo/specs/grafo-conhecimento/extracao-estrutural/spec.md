## Purpose

Extrair do código, de forma determinística e incremental, a estrutura que os agentes mais consultam (endpoints, tabelas e eventos) e mantê-la no grafo ligada aos serviços, com fonte rastreável.

## ADDED Requirements

### Requirement: Extração configurada por projeto
O sistema SHALL extrair estrutura apenas dos repositórios e com os extratores declarados em `extracao` no `schema.json` dos dados. Sem essa seção, o comando MUST informar que a extração não está configurada e não alterar o grafo. Os extratores embutidos MUST incluir rotas HTTP em Go, tabelas em migrations SQL e tópicos Kafka. Cada repositório extraído MUST corresponder a um nó `servico` existente, que é o dono dos itens extraídos.

#### Scenario: Projeto sem configuração
- **WHEN** um agente roda `kg extrair` no projeto `crm`, cujo schema não tem `extracao`
- **THEN** o comando termina sem alterar o grafo e informa como configurar

#### Scenario: Repositório sem nó de serviço
- **WHEN** `extracao.repos` cita um repositório sem `servico:<repo>` no grafo
- **THEN** o repositório é ignorado e o relatório o lista em `ignorados` com o motivo

### Requirement: Nós e arestas extraídos
Para cada item encontrado, o sistema SHALL criar ou atualizar um nó com id estável (`endpoint:<repo>-<metodo>-<rota>`, `tabela:<nome>`, `evento:<topico>`), título legível, resumo gerado a partir do que foi extraído, tag `extraido`, domínio do serviço dono e fonte `codigo` com linhas e hash. O sistema MUST ligar o serviço ao item por `expoe` (endpoint), `persiste-em` (tabela, quando a migration está no repositório do serviço), `publica` ou `consome` (evento), com descrição gerada. Um mesmo evento ou tabela citado por vários serviços MUST resultar num único nó com uma aresta por serviço.

#### Scenario: Rota em Go
- **WHEN** `enginex-wallet` tem `r.Post("/withdrawals", h.CriarSaque)` em `internal/http/rotas.go`, linha 42
- **THEN** existe `endpoint:enginex-wallet-post-withdrawals` com fonte nessa linha e a aresta `servico:enginex-wallet|expoe|endpoint:enginex-wallet-post-withdrawals`

#### Scenario: Evento entre serviços
- **WHEN** `enginex-payment` publica no tópico `payment.confirmed` e `enginex-wallet` consome o mesmo tópico
- **THEN** existe um único `evento:payment-confirmed`, com uma aresta `publica` do payment e uma `consome` da wallet

### Requirement: Extração incremental e não destrutiva
Uma nova extração SHALL ser idempotente: sem mudança no código, o grafo não muda. Um item cuja linha mudou de lugar MUST ter a fonte relocalizada; um item que desapareceu do código MUST ficar `obsoleto` com a nota "não encontrado na extração". A extração MUST NOT alterar título, resumo, detalhes ou fontes de nós sem a tag `extraido`, e MUST NOT remover arestas criadas por agentes; quando o id estável coincide com um nó escrito por agente, só acrescenta a fonte e as arestas que faltam. O modo `--simular` MUST devolver o relatório sem gravar.

#### Scenario: Reexecução sem mudanças
- **WHEN** a extração roda duas vezes seguidas sobre o mesmo código
- **THEN** a segunda execução relata zero criados, zero atualizados e o `graph.json` não muda

#### Scenario: Rota removida
- **WHEN** a rota `/withdrawals` é apagada do código e a extração roda
- **THEN** o endpoint fica `obsoleto`, e suas arestas também

#### Scenario: Nó escrito por agente preservado
- **WHEN** um agente já tinha criado `evento:payment-confirmed` com resumo próprio
- **THEN** a extração mantém o resumo e acrescenta só as fontes e arestas extraídas

### Requirement: Relatório da extração
O comando SHALL devolver (com `--json`) `criados`, `atualizados`, `obsoletos`, `arestas` e `ignorados`, por repositório, e os itens que um extrator encontrou mas não conseguiu interpretar, com arquivo e linha.

#### Scenario: Rota dinâmica
- **WHEN** uma rota é montada a partir de uma variável
- **THEN** ela aparece em `naoInterpretados` com arquivo e linha, e nenhum nó é criado para ela
