## Purpose

Permitir o uso seguro de bancos PostgreSQL gerenciados Neon e Supabase para persistir e recuperar os dados do Knowledge Base.

## ADDED Requirements

### Requirement: Configuração de bancos gerenciados

O sistema SHALL aceitar uma URL de conexão PostgreSQL válida do Neon ou Supabase por meio da configuração de banco existente, respeitando os parâmetros de segurança e TLS informados na URL.

#### Scenario: Conectar ao Neon
- **WHEN** uma URL segura e válida de um endpoint Neon suportado é configurada
- **THEN** o sistema conecta e inicializa o banco necessário para uso.

#### Scenario: Conectar ao Supabase
- **WHEN** uma URL segura e válida de um endpoint Supabase suportado é configurada
- **THEN** o sistema conecta e inicializa o banco necessário para uso.

### Requirement: Persistência e integridade

O sistema SHALL oferecer nos dois provedores as operações de persistência existentes, preservando dados após reinicialização e a atomicidade das operações que a exigem.

#### Scenario: Recuperar dados após reiniciar
- **WHEN** dados são gravados em um dos provedores e o sistema reinicia usando o mesmo banco
- **THEN** os dados gravados permanecem disponíveis.

#### Scenario: Falha de operação atômica
- **WHEN** uma operação atômica falha antes de ser concluída
- **THEN** suas alterações parciais não são persistidas.

### Requirement: Falhas seguras

O sistema MUST informar falhas de conexão ou inicialização sem expor senhas, tokens ou a URL com credenciais em mensagens e logs.

#### Scenario: Credenciais inválidas
- **WHEN** uma conexão falha por credenciais inválidas
- **THEN** o usuário recebe um erro e nenhuma senha ou URL com credenciais é revelada.

#### Scenario: Falha de conexão segura
- **WHEN** não é possível estabelecer a conexão com os requisitos TLS configurados
- **THEN** o sistema informa a falha sem degradar silenciosamente a segurança.

### Requirement: Orientação e compatibilidade

O sistema SHALL documentar como configurar cada provedor, os endpoints e modos de conexão efetivamente verificados e a necessidade de usar bancos dedicados para testes destrutivos.

#### Scenario: Configurar um provedor
- **WHEN** um usuário consulta as instruções de Neon ou Supabase
- **THEN** encontra exemplos sem segredos, instruções de conexão segura e os limites dos modos validados.

#### Scenario: Usar outro backend existente
- **WHEN** o usuário configura SQLite, Turso ou PostgreSQL existente
- **THEN** a seleção e as operações previamente disponíveis continuam funcionando.
