## Context

O KG deve substituir a dependência operacional de OpenSpec sem perder requisitos, Changes ativas, histórico ou capacidade de continuar desenvolvendo o próprio KG. A transição precisa ser verificável e reversível.

Dependências: Todas as cinco Changes anteriores. A fase 0 só termina quando todas forem implementadas e verificadas.

## Goals / Non-Goals

**Goals:** Importar specs vigentes, Changes ativas e arquivadas, propostas, design, tasks, deltas e metadados do OpenSpec. Oferecer simulação, relatório de cobertura, conflitos, itens não mapeados, IDs estáveis e importação idempotente. Validar fluxo completo de fase 0 no próprio KG antes de descontinuar a dependência; preservar originais durante a migração. Documentar instalação, operação e reversão para múltiplos projetos e harnesses.

**Non-Goals:** criar um novo harness, reescrever o KG inteiro ou introduzir dependência operacional de um provedor de LLM próprio. Nenhuma funcionalidade obrigatória da fase 0 é adiada.

## Decisions

1. Importador local lê estrutura spec-driven existente, inclusive capacidades aninhadas, Markdown com requisitos/cenários e deltas, .openspec.yaml, proposal/design/tasks e archive. Guardar referência de origem e hash, conteúdo não mapeado explicitamente; parser não inventa requisitos nem aprovação retroativa.

2. Mapear tarefas concluídas como estado importado, evidência como desconhecida quando ausente. Arquivo histórico importado não equivale a verificação nova. Gerar TOON e Canvas conforme contratos nativos; representar lacunas e itens que exigem revisão humana.

3. Dry-run sem mutação, relatório por arquivo/item e hash, plano idempotente por projeto; importação transacional e backup. Reexecutar não duplica dados nem sobrescreve alterações nativas sem conflito explícito.

4. Dogfooding: validar specs do próprio KG, Changes ativas e arquivo existentes; executar uma nova Change pelos cinco comandos nativos nos harnesses suportados e provar a rastreabilidade, impacto, conflito, verificação e arquivo.

5. Manter OpenSpec como ferramenta de implementação destas seis propostas até o gate de cutover. Somente depois de aprovação humana do relatório de migração e testes de aceitação, desativar comandos/integrações OpenSpec operacionais. Preservar histórico original Git e oferecer rollback; não remover arquivos automaticamente.

## Risks / Trade-offs

- Markdown histórico pode ser irregular e conter conteúdo fora do esquema. Relatar lacunas e bloquear migração destrutiva.
- Não assumir que todos os arquivos antigos estão atualizados ou que tarefas marcadas significam conformidade comprovada.

## Migration Plan

Implementar incrementalmente respeitando as dependências. Manter APIs existentes compatíveis, usar fixtures e dados descartáveis e não alterar dados de projetos reais sem autorização. O cutover definitivo pertence a `kg-openspec-migration`.
