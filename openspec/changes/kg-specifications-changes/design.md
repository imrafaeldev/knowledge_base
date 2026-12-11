## Context

O KG registra fatos observados, mas o comportamento esperado e sua evolução ainda dependem de OpenSpec externo. Uma especificação aprovada deve sobreviver à troca de harness e não ser reescrita automaticamente pela implementação.

Dependências: Nenhuma das novas Changes. Reutiliza armazenamento, autoria, diário e validação existentes.

## Goals / Non-Goals

**Goals:** Introduzir especificações normativas, requisitos com IDs estáveis, cenários de aceitação, Changes, decisões, tarefas e dependências. Manter deltas ADDED/MODIFIED/REMOVED/RENAMED com baseline explícita, revisões, aprovação e consolidação transacional. Separar fatos observados de requisitos vigentes e propostas; ligar entidades aos nós existentes sem duplicar semântica. Persistir e consultar tudo por projeto, via núcleo comum CLI/MCP.

**Non-Goals:** criar um novo harness, reescrever o KG inteiro ou introduzir dependência operacional de um provedor de LLM próprio. Nenhuma funcionalidade obrigatória da fase 0 é adiada.

## Decisions

1. Modelo de domínio independente da representação: specs vigentes, revisão de Change, operações delta, tarefas e relações tipadas. Identificadores estáveis e referências validadas; renomear título não troca identidade.

2. Estado explícito: rascunho → proposta → aprovada → em implementação → verificada → arquivada; cancelamento preserva histórico. Refinamento semântico invalida aprovação e verificação anteriores. Aprovação humana da revisão é obtida dentro dos fluxos existentes, sem comando extra obrigatório.

3. A baseline identifica versão/hash de cada requisito afetado. Consolidação sob lock revalida baseline e dependências; mudanças disjuntas podem coexistir, conflitos não são resolvidos por último escritor.

4. Guardar dados em data/<projeto>/, usando o mecanismo transacional existente onde aplicável. Para múltiplos arquivos, adotar staging + manifesto/commit point e recuperação determinística; rename isolado não garante transação multi-arquivo. O formato canônico TOON é definido pela Change kg-dual-representation; não introduzir outro documento autoritativo concorrente.

5. A API de domínio deve expor leitura, criação, revisão otimista, aprovação, atualização de tarefa, validação, simulação de delta, cancelamento e consolidação; MCP e CLI compartilham regras. O diário existente não se confunde com a entidade Change.

## Risks / Trade-offs

- Separar estado de execução e conteúdo aprovado evita invalidar a aprovação ao marcar uma tarefa concluída.
- A ausência de fonte de código é válida para uma proposta futura, mas não torna o requisito um fato verificado.

## Migration Plan

Implementar incrementalmente respeitando as dependências. Manter APIs existentes compatíveis, usar fixtures e dados descartáveis e não alterar dados de projetos reais sem autorização. O cutover definitivo pertence a `kg-openspec-migration`.
