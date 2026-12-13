## Purpose

Guiar a configuração inicial de banco de dados e perfis de agentes do KG pela CLI ou pela interface web, com preservação de dados e credenciais.

## ADDED Requirements

### Requirement: Fluxo inicial compartilhado

O sistema SHALL oferecer um wizard equivalente na CLI interativa e na interface web, compartilhando o estado de conclusão e as escolhas confirmadas.

#### Scenario: Primeiro uso na CLI
- **WHEN** uma instalação sem configuração inicial concluída inicia o fluxo interativo de setup na CLI
- **THEN** o usuário pode configurar banco e perfis de agentes no wizard.

#### Scenario: Primeiro uso na web sem banco
- **WHEN** uma instalação sem configuração concluída abre a interface web sem um banco configurado
- **THEN** o usuário pode acessar o wizard sem precisar conectar primeiro a um banco.

#### Scenario: Configuração já concluída
- **WHEN** a configuração inicial foi concluída por qualquer interface
- **THEN** o wizard não é iniciado automaticamente novamente em nenhuma delas e pode ser reaberto explicitamente.

#### Scenario: Execução não interativa
- **WHEN** um comando existente é executado sem terminal interativo
- **THEN** ele não fica bloqueado esperando respostas do wizard.

### Requirement: Seleção e teste de banco

O wizard SHALL permitir selecionar SQLite, Turso ou PostgreSQL local ou remoto, incluindo configuração para Neon e Supabase, e testar a conexão antes da confirmação final.

#### Scenario: Conexão válida
- **WHEN** o usuário informa uma configuração válida e solicita o teste
- **THEN** o sistema informa o sucesso e permite continuar para a confirmação.

#### Scenario: Conexão inválida
- **WHEN** o teste de conexão falha
- **THEN** o sistema mostra um erro sem segredos, permite corrigir a configuração e não marca o setup como concluído.

#### Scenario: Troca de banco existente
- **WHEN** o usuário escolhe um banco diferente do atualmente configurado
- **THEN** o wizard informa que os dados não serão migrados automaticamente e exige confirmação antes de aplicar.

### Requirement: Perfis dos agentes por harness

O wizard SHALL permitir configurar modelos e esforços suportados para os papéis do KG, incluindo orquestrador e níveis de execução, por harness, usando as capacidades e validações existentes.

#### Scenario: Configurar OpenCode
- **WHEN** o usuário seleciona OpenCode e escolhe um modelo e esforço suportados para o nível alto
- **THEN** a configuração confirmada fica disponível para a delegação desse nível no OpenCode.

#### Scenario: Configuração incompatível
- **WHEN** uma escolha viola uma capacidade conhecida do harness
- **THEN** o sistema informa o problema e não aplica a configuração incompatível.

#### Scenario: Harness indisponível
- **WHEN** um harness não está instalado ou não pode ser validado no ambiente
- **THEN** o wizard informa a limitação e não afirma que o perfil foi validado nesse harness.

### Requirement: Aplicação segura e reconfiguração

O sistema MUST proteger credenciais, preservar configurações e dados existentes e marcar o setup concluído somente após aplicação confirmada com sucesso.

#### Scenario: Revisar configuração existente
- **WHEN** uma instalação anterior sem marcador do wizard é detectada
- **THEN** o sistema apresenta suas escolhas existentes para revisão sem sobrescrevê-las automaticamente.

#### Scenario: Cancelamento ou falha
- **WHEN** o usuário cancela ou a aplicação falha
- **THEN** a configuração anterior é preservada e o wizard não é marcado como concluído.

#### Scenario: Credenciais
- **WHEN** o usuário informa uma credencial
- **THEN** o wizard informa onde será armazenada, não a grava em arquivo de projeto versionável nem a exibe em logs ou leituras posteriores.

#### Scenario: Alteração concorrente
- **WHEN** a configuração muda após a revisão e antes da confirmação
- **THEN** o sistema recusa a aplicação desatualizada e solicita nova revisão.

#### Scenario: Prioridade explícita
- **WHEN** uma configuração de banco é informada explicitamente pela CLI ou ambiente
- **THEN** sua precedência existente é preservada.
