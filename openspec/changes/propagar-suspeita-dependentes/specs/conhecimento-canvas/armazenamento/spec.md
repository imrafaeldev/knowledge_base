## ADDED Requirements

### Requirement: Apoio suspeito do canvas
O resumo e a leitura de um canvas SHALL incluir `apoioSuspeito`: a lista dos nós citados em `nos` cujo status efetivo é `suspeito`, com as divergências de cada um. A presença de nós suspeitos MUST NOT mudar o `estado` do canvas nem sua revisão. A lista MUST ser calculada na leitura, sem gravar o canvas.

#### Scenario: Canvas cita nó sob suspeita propagada
- **WHEN** o canvas `carteira-saque` cita `servico:enginex-wallet`, que ficou suspeito por propagação
- **THEN** `canvas_obter` e `canvas_listar` trazem `apoioSuspeito` com esse nó e a divergência `dependencia: ...`, e o `estado` continua `atual`

#### Scenario: Nada suspeito
- **WHEN** nenhum nó citado está suspeito
- **THEN** `apoioSuspeito` é uma lista vazia
