## Why

O projeto já dispõe de um backend PostgreSQL, mas seu uso com Neon e Supabase ainda não está documentado nem demonstrado por verificações específicas. Usuários precisam poder usar esses serviços como banco de dados sem perder as funcionalidades existentes ou expor credenciais.

## What Changes

- Suportar conexões PostgreSQL ao Neon e ao Supabase usando as URLs fornecidas pelos serviços.
- Validar inicialização, persistência, reconexão e operações essenciais nos dois provedores, incluindo erros e proteção de credenciais.
- Documentar configuração, conexão segura e limitações dos endpoints efetivamente verificados.
- Preservar SQLite, Turso e PostgreSQL existente; não incluir provisionamento de contas, migração automática de dados ou outros serviços das plataformas.

## Capabilities

### New Capabilities

- `managed-postgres`: Uso de Neon e Supabase como bancos PostgreSQL gerenciados para o Knowledge Base.

### Modified Capabilities

Nenhuma: ainda não há specs OpenSpec vigentes neste projeto.

## Impact

Potencialmente afeta `crates/kg-store`, testes de integração, configuração da CLI e documentação. Usa serviços externos e credenciais PostgreSQL; não pressupõe nova dependência ou alteração de API.
