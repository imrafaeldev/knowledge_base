## Why

Superar OpenSpec desde a fase 0 exige rastrear impacto e conflitos antes de implementar, além de verificar por evidências se código e requisitos correspondem. O grafo existente oferece fontes, relações e suspeita propagada.

## What Changes

- Calcular impacto por requisitos e vínculos com nós, serviços, módulos, endpoints, eventos, tabelas e fontes.
- Detectar conflitos estruturais entre Changes ativas e suspeitas semânticas explicáveis; exigir resolução explícita de conflitos bloqueantes.
- Rastrear requisito/cenário → implementação → evidências/testes, registrar execução e revisão avaliada.
- Detectar divergências, fontes alteradas e lacunas; impedir arquivo de mudanças sem conformidade verificável.

## Capabilities

### New Capabilities

- `kg-impact-conformance`: Calcular impacto por requisitos e vínculos com nós, serviços, módulos, endpoints, eventos, tabelas e fontes.

### Modified Capabilities

(nenhuma alteração normativa direta nas capacidades antigas; integração aditiva)

## Impact

- Dependências: kg-specifications-changes; kg-dual-representation para apresentação humana.
- Fase 0: obrigatória; não é uma evolução pós-MVP.
- Preservar a stack atual do repositório (Python, CLI/MCP e viewer estático), salvo decisão explicitamente aprovada em Change própria.
- Alterações propostas apenas; nenhuma implementação neste artefato.
