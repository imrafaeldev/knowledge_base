## ADDED Requirements

### Requirement: Apelidos gerados automaticamente
O sistema SHALL acrescentar apelidos a um nó, sem exigir parâmetros do agente, nos casos de alta precisão: (a) quando o título muda, o título anterior; (b) uma sigla entre parênteses no título e a expressão que ela abrevia; (c) a expansão de uma sigla do léxico embutido presente no título. Cada apelido gerado MUST ser registrado em `apelidosOrigem` com a regra que o gerou e MUST respeitar as mesmas validações dos apelidos declarados. Acrescentar apelidos gerados MUST NOT contar como revalidação. Um apelido removido explicitamente pelo agente MUST NOT ser gerado de novo para o mesmo nó.

#### Scenario: Título renomeado
- **WHEN** o título de `servico:enginex-wallet` muda de "Wallet" para "Carteira e ledger"
- **THEN** o nó ganha o apelido "Wallet", com `apelidosOrigem` = `titulo-anterior`

#### Scenario: Sigla no título
- **WHEN** um agente cria `regra-negocio:kyc-antes-do-saque` com título "Know Your Customer (KYC) antes do saque"
- **THEN** o nó ganha os apelidos "KYC" e "Know Your Customer"

#### Scenario: Apelido removido não volta
- **WHEN** o agente remove o apelido "Wallet" e depois o título muda de novo
- **THEN** "Wallet" não é acrescentado novamente

### Requirement: Apelidos sugeridos
Na criação, na atualização e em `kg_mostrar`, o sistema SHALL devolver `apelidosSugeridos`: termos que o nó ainda não tem e que alguém usaria para procurá-lo, cada um com o motivo. As fontes de sugestão MUST incluir traduções PT↔EN de termos do título (léxico embutido e grupos de `sinonimos` do projeto) e as lacunas de busca da sessão: um termo que apareceu em `termosAusentes` de uma consulta da mesma sessão MCP, quando o agente depois mostra, cria ou atualiza um nó. As sugestões MUST NOT ser gravadas sem que o agente as envie em `apelidos`.

#### Scenario: Busca sem resultado e depois o nó certo
- **WHEN** numa sessão MCP o agente busca "carteira saque" e recebe `termosAusentes: ["carteira"]`, e em seguida mostra `fluxo:saque-wallet`
- **THEN** a resposta de `kg_mostrar` traz `apelidosSugeridos` com "carteira" e o motivo "termo ausente na busca desta sessão"

#### Scenario: Tradução
- **WHEN** um agente cria um nó com título "Withdrawal limits"
- **THEN** `apelidosSugeridos` inclui "limites de saque"

### Requirement: Sinônimos do projeto mantidos por agentes
O sistema SHALL permitir que agentes listem, adicionem e removam grupos de `sinonimos` do `schema.json` dos dados (`kg_sinonimos` no MCP, `kg sinonimos` na CLI). A escrita MUST ser atômica, MUST aplicar as validações de sinônimos (uma palavra por termo, sem termo em dois grupos) e MUST falhar sem alterar o arquivo quando inválida. A manutenção SHALL propor grupos minerados: um par de termos que aparece como título/apelido traduzido em ao menos três nós.

#### Scenario: Agente acrescenta um grupo
- **WHEN** o agente adiciona o grupo `["carteira", "wallet"]`
- **THEN** o `schema.json` dos dados passa a ter o grupo, e uma busca por "carteira" expande para "wallet"

#### Scenario: Termo já usado em outro grupo
- **WHEN** o agente adiciona `["wallet", "conta"]` e "wallet" já está em outro grupo
- **THEN** a operação falha, indica o grupo existente e o arquivo não muda
