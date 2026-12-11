## ADDED Requirements

### Requirement: Bloqueio por falhas
O sistema DEVE bloquear a conta após cinco falhas.

#### Scenario: Quinta falha
- **WHEN** ocorre a quinta falha
- **THEN** a conta é bloqueada

## MODIFIED Requirements

### Requirement: Login com senha
O sistema DEVE validar a senha e o bloqueio antes de abrir a sessão.

#### Scenario: Senha correta
- **WHEN** a senha confere e a conta está livre
- **THEN** a sessão é aberta

## RENAMED Requirements

- FROM: `### Requirement: Sessão expira`
- TO: `### Requirement: Expiração da sessão`
