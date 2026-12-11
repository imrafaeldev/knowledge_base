## Context

Usar modelos de capacidade máxima para qualquer tarefa aumenta custo e não garante qualidade. O KG deve manter metodologia e contratos comuns enquanto cada harness executa tarefas no nível configurado, sem se transformar em um novo harness.

Dependências: kg-specifications-changes, kg-dual-representation, kg-impact-conformance, kg-harness-configuration.

## Goals / Non-Goals

**Goals:** Disponibilizar /kg:explore, /kg:propose, /kg:apply, /kg:verify e /kg:archive via prompts, skills e comandos nativos. Classificar cada tarefa como simples, medio, alto ou complexo, com justificativa; orquestrador coordena, não é um quinto nível. Delegar pelo harness ativo para os quatro agentes configurados, respeitando dependências, contexto, isolamento e resultados. Permitir revisão humana de classificação, escalonamento limitado e auditável e retomada sem duplicar efeitos.

**Non-Goals:** criar um novo harness, reescrever o KG inteiro ou introduzir dependência operacional de um provedor de LLM próprio. Nenhuma funcionalidade obrigatória da fase 0 é adiada.

## Decisions

1. Prompts são entradas curtas; skills descrevem método; MCP/CLI impõem contratos, estado, persistência e gates. /kg:explore consulta grafo/specs e não implementa; /kg:propose produz Change TOON + Canvas e classifica tarefas; /kg:apply exige aprovação da revisão (obtida no fluxo, sem comando separado); /kg:verify verifica evidências; /kg:archive consolida specs e conhecimento.

2. Quatro níveis definidos por critérios de risco, ambiguidade, alcance, concorrência, criticidade e capacidade de teste, não pelo tamanho da descrição. Simples: alteração localizada e reversível; medio: implementação convencional; alto: integração/refatoração com múltiplos componentes; complexo: arquitetura, invariantes críticas, concorrência ou migração delicada. Registrar justificativa e permitir override humano.

3. Os cinco agentes têm papéis comuns entre harnesses. O orquestrador usa perfil de custo-benefício escolhido, lê DAG, despacha tarefas elegíveis, limita paralelismo e evita edição concorrente dos mesmos recursos. Agentes recebem contexto mínimo relevante, revisão, critérios e IDs; retornam evidências e resultado, não nova fonte da verdade.

4. Adapters usam mecanismos nativos de delegação, sem criar runtime LLM próprio. Se a versão do harness não permite escolher o modelo/esforço na delegação, informar bloqueio ou alternativa explicitamente aprovada; nunca fingir que o agente executou no modelo solicitado.

5. Escalonamento opcional configurável, limitado e registrado, sem downgrade silencioso: tentativa falha por complexidade, não por configuração inválida ou teste determinístico; orquestrador pode reclassificar com motivo. Checkpoints de execução, leases, idempotência e retomada; reconciliar conflitos antes de repetir ações.

6. Integrar ciclo UI obrigatório existente, autoria e sessão, contexto antes de editar e registro ao final. Não criar subagentes especializados por frontend/backend como taxonomia de routing; os fluxos de qualidade existentes continuam válidos.

## Risks / Trade-offs

- Orquestração paralela pode causar conflito de código; usar dependências e exclusão de escopo, execução serial quando não houver isolamento.
- O orquestrador não pode conceder aprovação humana nem marcar verificação sem evidência.

## Migration Plan

Implementar incrementalmente respeitando as dependências. Manter APIs existentes compatíveis, usar fixtures e dados descartáveis e não alterar dados de projetos reais sem autorização. O cutover definitivo pertence a `kg-openspec-migration`.
