## ADDED Requirements

### Requirement: Cinco fluxos simples
O KG SHALL oferecer os cinco comandos nomeados kg:explore, kg:propose, kg:apply, kg:verify e kg:archive em cada harness suportado, via seus mecanismos de comandos/skills e MCP. A interação MUST manter um fluxo simples e não exigir comandos extras para refinamento ou aprovação.

#### Scenario: Proposta
- **WHEN** o usuário chama kg:propose para uma ideia
- **THEN** o fluxo consulta o KG, cria TOON e Canvas da mesma revisão e apresenta a proposta

#### Scenario: Exploração
- **WHEN** o usuário chama kg:explore
- **THEN** o fluxo investiga e discute sem editar código ou specs vigentes

### Requirement: Classificação individual
Cada tarefa SHALL registrar nível simples, medio, alto ou complexo e motivo; a classificação MUST ser visível no Canvas e revisável pelo usuário. Orquestrador não é nível de tarefa.

#### Scenario: Change heterogênea
- **WHEN** uma Change contém ajustes locais e transações críticas
- **THEN** as tarefas recebem níveis independentes e justificativas distintas

#### Scenario: Override
- **WHEN** o usuário altera o nível de uma tarefa antes da execução
- **THEN** a decisão é persistida e a próxima delegação usa o nível escolhido

### Requirement: Delegação nativa e rastreável
O orquestrador SHALL resolver o perfil do harness ativo e despachar tarefas prontas ao agente correspondente, registrando configuração efetivamente utilizada ou impossibilidade de confirmá-la. MUST respeitar DAG, exclusão de escopo, aprovação e gates de qualidade.

#### Scenario: Modelos distintos
- **WHEN** uma tarefa simples e outra complexa estão prontas
- **THEN** o harness recebe as duas delegações com os perfis configurados para cada nível

#### Scenario: Dependência pendente
- **WHEN** uma tarefa depende de outra não concluída
- **THEN** ela não é delegada

#### Scenario: Delegação incompatível
- **WHEN** o harness não oferece o mecanismo necessário
- **THEN** o fluxo fica bloqueado com diagnóstico, sem substituição silenciosa

### Requirement: Retomada e escalonamento
O sistema SHALL registrar tentativas, estado, agente, resultado e evidências. Retomada MUST reconciliar estado real antes de executar novamente; escalonamento automático, quando habilitado, MUST respeitar limites, registrar motivo e preservar aprovação da revisão.

#### Scenario: Interrupção
- **WHEN** uma sessão termina após concluir parte das tarefas
- **THEN** a retomada não repete tarefas concluídas sem necessidade

#### Scenario: Escalonamento
- **WHEN** uma tarefa simples excede o limite de capacidade definido
- **THEN** o orquestrador pode promovê-la conforme política, com histórico e limite de tentativas
