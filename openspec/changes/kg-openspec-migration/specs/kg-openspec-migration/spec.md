## ADDED Requirements

### Requirement: Importação preservadora
O KG SHALL importar especificações, Changes ativas/arquivadas e metadados OpenSpec com origem/hash, preservando enunciados, cenários, deltas, decisões e tarefas. Conteúdo não interpretável MUST ser preservado e apontado em relatório, sem inferir fatos.

#### Scenario: Capacidade aninhada
- **WHEN** o repositório contém specs em caminhos com vários níveis
- **THEN** a importação preserva identidade e estrutura das capacidades

#### Scenario: Histórico sem prova
- **WHEN** uma Change arquivada contém tarefas marcadas sem evidências
- **THEN** o estado histórico é importado sem afirmar conformidade verificada

### Requirement: Migração segura e idempotente
O importador SHALL oferecer simulação sem escrita, relatório de cobertura, backup e aplicação recuperável. Reimportação MUST evitar duplicatas e recusar sobrescrita silenciosa de dados nativos.

#### Scenario: Simulação
- **WHEN** o usuário executa migração em dry-run
- **THEN** obtém contagens, mapeamentos, erros e lacunas sem alterar arquivos

#### Scenario: Reimportação
- **WHEN** o mesmo snapshot é importado novamente
- **THEN** não surgem Changes ou requisitos duplicados

#### Scenario: Conflito de origem
- **WHEN** um requisito importado foi modificado nativamente
- **THEN** o importador exige resolução explícita

### Requirement: Gate obrigatório de fase 0
O produto SHALL considerar fase 0 concluída somente após as cinco Changes predecessoras e a migração verificadas, e teste de ponta a ponta de explore, propose, apply, verify e archive em Codex, Claude Code e OpenCode, com configurações independentes, TOON/Canvas, impacto, conflito e conformidade. O cutover MUST exigir aprovação humana e manter rollback.

#### Scenario: Harness incompleto
- **WHEN** um harness não executa delegação conforme contrato
- **THEN** a fase 0 permanece incompleta e a dependência OpenSpec não é removida

#### Scenario: Cutover aprovado
- **WHEN** a migração foi validada e todos os gates foram cumpridos
- **THEN** o KG assume autoridade normativa e o usuário pode desativar OpenSpec preservando o histórico
