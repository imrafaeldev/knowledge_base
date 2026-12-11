## Why

Usar modelos de capacidade máxima para qualquer tarefa aumenta custo e não garante qualidade. O KG deve manter metodologia e contratos comuns enquanto cada harness executa tarefas no nível configurado, sem se transformar em um novo harness.

## What Changes

- Disponibilizar /kg:explore, /kg:propose, /kg:apply, /kg:verify e /kg:archive via prompts, skills e comandos nativos.
- Classificar cada tarefa como simples, medio, alto ou complexo, com justificativa; orquestrador coordena, não é um quinto nível.
- Delegar pelo harness ativo para os quatro agentes configurados, respeitando dependências, contexto, isolamento e resultados.
- Permitir revisão humana de classificação, escalonamento limitado e auditável e retomada sem duplicar efeitos.

## Capabilities

### New Capabilities

- `kg-agent-orchestration`: Disponibilizar /kg:explore, /kg:propose, /kg:apply, /kg:verify e /kg:archive via prompts, skills e comandos nativos.

### Modified Capabilities

(nenhuma alteração normativa direta nas capacidades antigas; integração aditiva)

## Impact

- Dependências: kg-specifications-changes, kg-dual-representation, kg-impact-conformance, kg-harness-configuration.
- Fase 0: obrigatória; não é uma evolução pós-MVP.
- Preservar a stack atual do repositório (Python, CLI/MCP e viewer estático), salvo decisão explicitamente aprovada em Change própria.
- Alterações propostas apenas; nenhuma implementação neste artefato.
