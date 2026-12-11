## Purpose

Responder o que o kg sabe sobre um arquivo ou diretório de código, a partir das fontes registradas, com o estado atual de cada fonte, para que o agente tenha o contexto no momento em que lê ou edita o código.

## ADDED Requirements

### Requirement: Consulta por arquivo
O sistema SHALL receber um caminho (`<repo>/<caminho>` ou relativo ao workspace) e, opcionalmente, um intervalo de linhas, e devolver os nós, arestas e canvases não obsoletos com alguma fonte que cite esse arquivo ou, se o caminho for um diretório, algum arquivo dentro dele. Cada resultado MUST trazer id, natureza, título, resumo (nós), status efetivo e as fontes que casaram com as linhas registradas. Com intervalo de linhas, os itens cujas linhas se sobrepõem ao intervalo MUST vir primeiro, seguidos dos que citam o arquivo inteiro e depois dos que citam outras linhas.

#### Scenario: Arquivo citado por regra e por canvas
- **WHEN** o agente consulta `enginex-wallet/internal/withdraw/service.go` com linhas 40–80
- **THEN** recebe primeiro a regra cuja fonte cobre as linhas 42–60, depois os demais itens que citam o arquivo, incluindo o canvas `carteira-saque`

#### Scenario: Arquivo sem conhecimento
- **WHEN** nenhum item cita o arquivo
- **THEN** a resposta é uma lista vazia com `semConhecimento: true`

### Requirement: Estado atual das fontes na consulta
Para cada fonte que casou, a consulta SHALL calcular na hora o estado (`confere`, `movida` com as linhas novas, `alterada`, `removida`, `indisponivel`) sem gravar o grafo. Itens com alguma fonte `alterada` ou `removida` MUST ser marcados com `confirmar: true` e a divergência, para que o agente os revalide enquanto olha o código.

#### Scenario: Código mudou desde o registro
- **WHEN** o trecho citado por um nó foi alterado depois do registro
- **THEN** o nó vem com `confirmar: true`, a fonte com estado `alterada`, e o `graph.json` não muda

### Requirement: Saída para hooks
`kg sobre --hook` SHALL ler do stdin o JSON de evento de ferramenta do Claude Code, extrair o caminho do arquivo da ferramenta (`Read`, `Edit`, `Write`) e emitir o contexto adicional no formato aceito pelo host: um resumo de até 12 linhas com os itens mais relevantes, os marcados para confirmação e a dica de `kg_sobre_arquivo` para o restante. O comando MUST emitir nada (e sair com sucesso) quando o arquivo não tem conhecimento, quando o mesmo arquivo já foi informado na mesma sessão ou quando ocorrer qualquer erro, sem nunca bloquear a ferramenta do agente. O tempo de execução MUST ficar abaixo de 500 ms no grafo do enginex.

#### Scenario: Primeira leitura do arquivo na sessão
- **WHEN** o agente lê `internal/withdraw/service.go` pela primeira vez na sessão e há três itens sobre ele
- **THEN** o hook injeta um resumo com os três itens e a ferramenta segue normalmente

#### Scenario: Segunda leitura
- **WHEN** o agente lê o mesmo arquivo de novo na mesma sessão
- **THEN** o hook não injeta nada
