## Why

O KG deve substituir a dependência operacional de OpenSpec sem perder requisitos, Changes ativas, histórico ou capacidade de continuar desenvolvendo o próprio KG. A transição precisa ser verificável e reversível.

## What Changes

- Importar specs vigentes, Changes ativas e arquivadas, propostas, design, tasks, deltas e metadados do OpenSpec.
- Oferecer simulação, relatório de cobertura, conflitos, itens não mapeados, IDs estáveis e importação idempotente.
- Validar fluxo completo de fase 0 no próprio KG antes de descontinuar a dependência; preservar originais durante a migração.
- Documentar instalação, operação e reversão para múltiplos projetos e harnesses.

## Capabilities

### New Capabilities

- `kg-openspec-migration`: Importar specs vigentes, Changes ativas e arquivadas, propostas, design, tasks, deltas e metadados do OpenSpec.

### Modified Capabilities

(nenhuma alteração normativa direta nas capacidades antigas; integração aditiva)

## Impact

- Dependências: Todas as cinco Changes anteriores. A fase 0 só termina quando todas forem implementadas e verificadas.
- Fase 0: obrigatória; não é uma evolução pós-MVP.
- Preservar a stack atual do repositório (Python, CLI/MCP e viewer estático), salvo decisão explicitamente aprovada em Change própria.
- Alterações propostas apenas; nenhuma implementação neste artefato.
