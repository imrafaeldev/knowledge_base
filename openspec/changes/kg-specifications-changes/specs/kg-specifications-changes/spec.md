## ADDED Requirements

### Requirement: Especificação normativa e isolamento
O KG SHALL manter requisitos vigentes identificáveis por projeto e capacidade, com enunciado normativo, cenários identificáveis, revisão e vínculos opcionais ao grafo. Uma Change MUST conter objetivo, escopo, não objetivos, design/decisões, deltas e tarefas com dependências; nenhum dado proposto altera automaticamente a baseline vigente.

#### Scenario: Proposta não altera a baseline
- **WHEN** um requisito vigente é modificado por uma Change proposta
- **THEN** a leitura da especificação vigente conserva a versão anterior e a leitura da Change mostra a diferença

#### Scenario: Projetos independentes
- **WHEN** dois projetos usam o mesmo identificador local
- **THEN** as consultas e mutações permanecem isoladas

### Requirement: Deltas e identidade estável
O sistema SHALL simular e aplicar adição, modificação, remoção e renomeação explícitas de requisitos; MUST validar existência, unicidade, referências, cenários, dependências acíclicas e revisão-base. A remoção deve preservar histórico.

#### Scenario: Delta inválido
- **WHEN** uma modificação referencia requisito inexistente
- **THEN** a validação recusa a Change com diagnóstico localizado e não altera a baseline

#### Scenario: Renomeação
- **WHEN** um requisito muda de nome
- **THEN** sua identidade, histórico e rastreabilidade permanecem íntegros

### Requirement: Ciclo de vida e aprovação
O sistema SHALL validar transições e registrar ator, sessão, revisão e instante da aprovação humana e da verificação. Alteração semântica após aprovação MUST exigir nova aprovação; progresso operacional não modifica a revisão semântica. Arquivamento exige revisão aprovada, tarefas obrigatórias concluídas e verificação válida.

#### Scenario: Revisão alterada
- **WHEN** uma Change aprovada recebe alteração de requisito
- **THEN** a aprovação e a verificação anteriores deixam de autorizar implementação ou arquivo

#### Scenario: Arquivo prematuro
- **WHEN** uma tarefa obrigatória está pendente
- **THEN** o arquivamento é recusado

### Requirement: Concorrência e consolidação
O sistema SHALL usar revisão otimista, trava e commit recuperável para consolidar deltas e histórico, sem sobrescrever baseline alterada ou deixar estados parciais. Uma repetição do mesmo arquivamento MUST ser idempotente.

#### Scenario: Duas Changes concorrentes
- **WHEN** duas Changes alteram a mesma revisão de requisito e a primeira é arquivada
- **THEN** a segunda exige rebase e resolução explícita

#### Scenario: Falha de persistência
- **WHEN** o processo é interrompido durante a consolidação
- **THEN** a recuperação expõe a versão antiga ou a nova integralmente, nunca uma combinação
