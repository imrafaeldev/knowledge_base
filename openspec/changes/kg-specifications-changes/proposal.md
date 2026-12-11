## Why

O KG registra fatos observados, mas o comportamento esperado e sua evolução ainda dependem de OpenSpec externo. Uma especificação aprovada deve sobreviver à troca de harness e não ser reescrita automaticamente pela implementação.

## What Changes

- Introduzir especificações normativas, requisitos com IDs estáveis, cenários de aceitação, Changes, decisões, tarefas e dependências.
- Manter deltas ADDED/MODIFIED/REMOVED/RENAMED com baseline explícita, revisões, aprovação e consolidação transacional.
- Separar fatos observados de requisitos vigentes e propostas; ligar entidades aos nós existentes sem duplicar semântica.
- Persistir e consultar tudo por projeto, via núcleo comum CLI/MCP.

## Capabilities

### New Capabilities

- `kg-specifications-changes`: Introduzir especificações normativas, requisitos com IDs estáveis, cenários de aceitação, Changes, decisões, tarefas e dependências.

### Modified Capabilities

(nenhuma alteração normativa direta nas capacidades antigas; integração aditiva)

## Impact

- Dependências: Nenhuma das novas Changes. Reutiliza armazenamento, autoria, diário e validação existentes.
- Fase 0: obrigatória; não é uma evolução pós-MVP.
- Preservar a stack atual do repositório (Python, CLI/MCP e viewer estático), salvo decisão explicitamente aprovada em Change própria.
- Alterações propostas apenas; nenhuma implementação neste artefato.
