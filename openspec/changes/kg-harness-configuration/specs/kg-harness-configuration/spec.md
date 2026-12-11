## ADDED Requirements

### Requirement: Painel local de configuração
O comando /kg:config SHALL abrir o painel no navegador local ou retornar URL segura quando não puder abrir. O painel MUST permitir ler, editar, validar e salvar os cinco papéis independentemente para Codex, Claude Code e OpenCode.

#### Scenario: Perfis isolados
- **WHEN** o usuário muda o agente medio do OpenCode
- **THEN** as configurações de Codex e Claude Code permanecem inalteradas

#### Scenario: Servidor indisponível
- **WHEN** o comando não consegue iniciar ou abrir o browser
- **THEN** o KG fornece diagnóstico explícito sem declarar sucesso

### Requirement: Validação por capacidades
O KG SHALL validar provedor, modelo, esforço e variante contra capacidades e configuração do harness, com catálogo disponível ou entrada explícita validável. Combinações não suportadas MUST ser recusadas com motivo.

#### Scenario: Esforço não suportado
- **WHEN** o modelo escolhido não aceita xhigh no harness
- **THEN** a UI informa a incompatibilidade e não grava uma configuração ativa inválida

#### Scenario: Provedor misto
- **WHEN** OpenCode possui dois provedores configurados
- **THEN** o usuário pode escolher modelos de provedores distintos para papéis diferentes

### Requirement: Aplicação nativa segura
Cada adapter SHALL gerar configuração nativa para os cinco agentes, oferecer preview e aplicar com backup, idempotência, preservação de terceiros e recuperação de falhas. A configuração MUST NOT incluir chaves ou tokens.

#### Scenario: Agente de terceiros
- **WHEN** o usuário já possui um agente personalizado
- **THEN** aplicar KG mantém o agente e altera apenas os itens gerenciados

#### Scenario: Falha de escrita
- **WHEN** a aplicação falha após gerar parte dos arquivos
- **THEN** o adapter restaura o estado anterior ou apresenta recuperação verificável

### Requirement: Segurança da configuração
As operações de escrita SHALL exigir sessão local válida e proteção contra requisições cross-origin; MUST NOT funcionar por exposição de rede do viewer. Valores sensíveis e conteúdo de credenciais não devem aparecer em logs.

#### Scenario: Origem externa
- **WHEN** uma página de outra origem tenta gravar configurações
- **THEN** a requisição é recusada sem mutação

#### Scenario: Escuta ampla
- **WHEN** o visualizador está servido em endereço não loopback
- **THEN** as rotas de configuração de escrita permanecem indisponíveis
