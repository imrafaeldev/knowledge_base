# autenticacao Specification

## Purpose
Controla o acesso de pessoas ao sistema.

## Requirements

### Requirement: Login com senha
O sistema DEVE validar a senha antes de abrir a sessão.

#### Scenario: Senha correta
- **WHEN** a senha confere
- **THEN** a sessão é aberta

#### Scenario: Senha errada
- **WHEN** a senha não confere
- **THEN** o acesso é negado

### Requirement: Sessão expira
A sessão expira por inatividade.

### Notas de operação
Tabela solta, fora do esquema.
