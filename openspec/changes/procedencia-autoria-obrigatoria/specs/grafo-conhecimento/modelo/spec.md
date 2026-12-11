## ADDED Requirements

### Requirement: Origem de nós e arestas
Todo nó SHALL ter o bloco `origem` e toda aresta o bloco `procedencia` (mesma estrutura; nas arestas o campo `origem` já é o nó de saída), com `criadoPor` e `sessao` definidos na criação, e `atualizadoPor`, `atualizadoEm` e `sessaoAtualizacao` atualizados a cada mudança de conteúdo, classificação ou revalidação. Toda entrada de `ciclo.historico` MUST conter `por` e `sessao`. Itens existentes sem o bloco MUST ser completados pela manutenção com `criadoPor: "desconhecido"` e sem sessão, e `kg validar` MUST aceitar esse valor.

#### Scenario: Criação por agente
- **WHEN** o servidor MCP do Claude Code, na sessão `s-7f3a`, cria `conceito:pool-de-dominios`
- **THEN** o nó tem `origem: {criadoPor: "claude", sessao: "s-7f3a"}`

#### Scenario: Aresta criada por agente
- **WHEN** o mesmo servidor liga `conceito:pool-de-dominios` a outro nó
- **THEN** a aresta tem `procedencia: {criadoPor: "claude", sessao: "s-7f3a"}` e `origem` continua sendo `conceito:pool-de-dominios`

#### Scenario: Atualização por outro agente
- **WHEN** o opencode, na sessão `s-91bc`, revalida esse nó como `inalterado`
- **THEN** `origem.atualizadoPor` é `opencode`, `sessaoAtualizacao` é `s-91bc` e a entrada de histórico tem `por` e `sessao`

### Requirement: Fonte apoiada em código não commitado
Ao registrar ou recalcular uma fonte `codigo` local de um repositório git, o sistema SHALL verificar se o arquivo citado tem mudanças não commitadas ou não está rastreado. Nesse caso, a fonte MUST ser gravada com `naoCommitado: true` e a resposta MUST trazer um aviso, inclusive num repositório ainda sem commits. Um arquivo ignorado pelo git nunca será commitado: a fonte MUST NOT receber `naoCommitado`, e a resposta MUST trazer um aviso distinto, sem gravá-lo. Quando, numa verificação posterior, o arquivo estiver commitado com o mesmo conteúdo, a marcação MUST ser removida e o `commit` atualizado.

#### Scenario: Fato sobre código em edição
- **WHEN** um agente cria um nó citando `enginex-wallet:internal/ledger/saldo.go`, que tem mudanças não commitadas
- **THEN** a fonte é gravada com `naoCommitado: true` e a resposta avisa

#### Scenario: Código commitado depois
- **WHEN** o arquivo é commitado sem outras mudanças e a verificação de fontes roda
- **THEN** a fonte perde `naoCommitado` e passa a ter o novo `commit`

#### Scenario: Arquivo ignorado pelo git
- **WHEN** um agente cria um nó citando um arquivo coberto pelo `.gitignore` do repositório
- **THEN** a fonte não tem `naoCommitado` e a resposta avisa que a fonte é ignorada pelo git

### Requirement: Consulta por autor e por sessão
A busca e as pendências SHALL aceitar o filtro `por`. O sistema SHALL listar tudo que uma sessão criou ou alterou (nós, arestas e canvases, com a operação e o instante), e o relatório de saúde SHALL incluir `porAgente` (criados e revalidados por agente) e `semAutoria`.

#### Scenario: Auditoria de uma sessão
- **WHEN** o agente pede `kg sessao s-91bc --json`
- **THEN** recebe a lista de itens criados, atualizados e revalidados nessa sessão, com operação e instante
