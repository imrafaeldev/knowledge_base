## Why

Agentes precisam de uma Change compacta e determinística; humanos precisam entendê-la e aprová-la sem interpretar arquivos extensos. Duas fontes normativas independentes criariam divergência.

## What Changes

- Persistir change.toon como contrato semântico para máquinas e canvas.json como representação humana derivada, com revisão e hash.
- Estender Canvas DSL com referências resolvíveis a requisitos, cenários, decisões, tarefas, deltas e nós; renderizar comparações, fluxos e progresso.
- Validar cobertura e consistência das duas representações antes de aprovação; gerar/regenerar Canvas por agentes com dados normativos vinculados.
- Disponibilizar leitura estruturada, compacta e visual pelo MCP/CLI e visualizador.

## Capabilities

### New Capabilities

- `kg-dual-representation`: Persistir change.toon como contrato semântico para máquinas e canvas.json como representação humana derivada, com revisão e hash.

### Modified Capabilities

(nenhuma alteração normativa direta nas capacidades antigas; integração aditiva)

## Impact

- Dependências: kg-specifications-changes.
- Fase 0: obrigatória; não é uma evolução pós-MVP.
- Preservar a stack atual do repositório (Python, CLI/MCP e viewer estático), salvo decisão explicitamente aprovada em Change própria.
- Alterações propostas apenas; nenhuma implementação neste artefato.
