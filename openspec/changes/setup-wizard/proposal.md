## Why

A configuração inicial de banco e perfis de modelos para os agentes do KG está distribuída entre opções da CLI, variáveis de ambiente e a tela de configuração. Um fluxo guiado na primeira instalação deve tornar essas escolhas claras sem exigir configuração manual dispersa.

## What Changes

- Oferecer um wizard de primeira configuração tanto na CLI quanto na interface web, com etapas equivalentes e uma configuração compartilhada.
- Permitir selecionar SQLite, Turso, PostgreSQL local ou remoto, incluindo Neon e Supabase, e validar a conexão antes de confirmar.
- Configurar por harness os modelos e esforços disponíveis para os papéis do KG, incluindo orquestrador e níveis de execução, respeitando as capacidades de cada harness.
- Apresentar o wizard automaticamente apenas enquanto a configuração inicial não estiver concluída; permitir reconfiguração explícita.
- Preservar instalações e dados existentes, proteger credenciais e manter o uso automatizado sem prompts inesperados.

## Capabilities

### New Capabilities

- `initial-setup-wizard`: Configuração inicial compartilhada de persistência e perfis de agentes pelas interfaces CLI e web.

### Modified Capabilities

Nenhuma: não há specs OpenSpec vigentes.

## Impact

CLI e instalação em `crates/kg-cli`, abertura do armazenamento em `crates/kg-store`, configuração e adaptação de harnesses em `crates/kg-engine`, API em `crates/kg-server` e interface em `apps/web`. A Change `neon-supabase-postgres` está em andamento: o wizard não pressupõe compatibilidade já verificada nem implementa os backends dessa Change.
