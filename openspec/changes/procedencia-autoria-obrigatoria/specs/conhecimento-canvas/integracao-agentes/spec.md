## ADDED Requirements

### Requirement: Autoria obrigatória com sessão
Toda operação de escrita (MCP ou CLI) SHALL ter um autor, vindo do argumento `por` ou de `KG_AGENTE`; sem nenhum dos dois, a operação MUST falhar sem alterar dados, com o código `AUTORIA_AUSENTE` e a dica de definir `KG_AGENTE`. O servidor MCP SHALL identificar a sessão por `KG_SESSAO`, quando definido, ou por um id gerado ao iniciar o processo, e aplicá-lo a todas as escritas do processo; a CLI SHALL usar `KG_SESSAO` ou gerar um id por chamada. Canvases MUST registrar `sessao` em cada entrada de `historico` e deixar de usar `"desconhecido"` para escritas novas.

#### Scenario: Escrita sem autor
- **WHEN** um processo sem `KG_AGENTE` chama `kg adicionar-no` sem `--por`
- **THEN** a operação falha com `AUTORIA_AUSENTE` e o grafo não muda

#### Scenario: Sessão estável no processo MCP
- **WHEN** o mesmo servidor MCP cria um nó e depois um canvas
- **THEN** as duas escritas registram a mesma `sessao`
