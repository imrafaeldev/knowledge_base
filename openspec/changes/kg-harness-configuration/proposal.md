## Why

O usuário utiliza Codex, Claude Code e OpenCode e quer definir modelo, provedor e esforço por nível de tarefa, independentemente para cada harness, sem editar múltiplos arquivos manualmente.

## What Changes

- Criar /kg:config, que abre painel local no browser para configurar cinco agentes por harness.
- Configurar simples, medio, alto, complexo e orquestrador com provedor, modelo e esforço/variante conforme capacidades reais.
- Descobrir configurações/modelos disponíveis quando suportado; validar, visualizar diff e aplicar adapters nativos de forma idempotente, com backup.
- Preservar configurações de terceiros, não armazenar credenciais nem exigir API própria do KG.

## Capabilities

### New Capabilities

- `kg-harness-configuration`: Criar /kg:config, que abre painel local no browser para configurar cinco agentes por harness.

### Modified Capabilities

(nenhuma alteração normativa direta nas capacidades antigas; integração aditiva)

## Impact

- Dependências: Nenhuma das novas Changes; reutiliza servidor, instalação e diagnóstico atuais. É pré-requisito para kg-agent-orchestration.
- Fase 0: obrigatória; não é uma evolução pós-MVP.
- Preservar a stack atual do repositório (Python, CLI/MCP e viewer estático), salvo decisão explicitamente aprovada em Change própria.
- Alterações propostas apenas; nenhuma implementação neste artefato.
