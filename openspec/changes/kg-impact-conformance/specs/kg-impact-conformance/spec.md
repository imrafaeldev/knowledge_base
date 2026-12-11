## ADDED Requirements

### Requirement: Impacto rastreável
O KG SHALL produzir relatório de impacto de cada Change com entidades afetadas, caminhos de dependência, fontes, grau de certeza e lacunas. O relatório MUST indicar revisão e não afirmar cobertura completa quando faltar conhecimento.

#### Scenario: Dependência transitiva
- **WHEN** um requisito afeta um endpoint consumido por outro serviço
- **THEN** o relatório inclui o consumidor com caminho e razão

#### Scenario: Grafo incompleto
- **WHEN** um requisito não possui vínculos de implementação
- **THEN** o relatório expõe a lacuna e não inventa entidades

### Requirement: Conflitos concorrentes
O sistema SHALL detectar conflitos estruturais entre Changes ativas e baseline, distinguir avisos inferidos e bloquear avanço quando houver conflito normativo não resolvido.

#### Scenario: Alterações incompatíveis
- **WHEN** uma Change remove requisito que outra modifica
- **THEN** ambas são sinalizadas e a consolidação incompatível não é permitida

#### Scenario: Aviso inferido
- **WHEN** duas Changes referenciam o mesmo arquivo mas requisitos diferentes
- **THEN** o sistema mostra sobreposição sem classificá-la automaticamente como conflito comprovado

### Requirement: Verificação por evidência
O sistema SHALL exigir cobertura de cada cenário aplicável, com evidência rastreável, resultado e revisão. Estados de conformidade MUST distinguir aprovado, falhou, não verificado e desatualizado; exceção manual exige justificativa e aprovação explícita, sem mascarar ausência de prova.

#### Scenario: Teste falha
- **WHEN** um cenário obrigatório tem resultado de teste falho
- **THEN** a Change não é verificada nem arquivável

#### Scenario: Evidência ausente
- **WHEN** uma tarefa concluída não possui evidência para um cenário
- **THEN** o cenário permanece não verificado

#### Scenario: Fonte mudou
- **WHEN** o hash de código usado na evidência diverge
- **THEN** a verificação passa a desatualizada e precisa ser refeita

### Requirement: Drift sem alteração normativa
O KG SHALL detectar alterações nas fontes ligadas às especificações vigentes e registrar divergências ou suspeitas com contexto e ação recomendada. O detector MUST NOT alterar requisitos aprovados.

#### Scenario: Alteração fora da Change
- **WHEN** um contrato de endpoint ligado a requisito muda no código
- **THEN** o KG sinaliza a discrepância e conserva o requisito vigente
