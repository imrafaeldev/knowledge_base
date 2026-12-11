## Context

Agentes precisam de uma Change compacta e determinística; humanos precisam entendê-la e aprová-la sem interpretar arquivos extensos. Duas fontes normativas independentes criariam divergência.

Dependências: kg-specifications-changes.

## Goals / Non-Goals

**Goals:** Persistir change.toon como contrato semântico para máquinas e canvas.json como representação humana derivada, com revisão e hash. Estender Canvas DSL com referências resolvíveis a requisitos, cenários, decisões, tarefas, deltas e nós; renderizar comparações, fluxos e progresso. Validar cobertura e consistência das duas representações antes de aprovação; gerar/regenerar Canvas por agentes com dados normativos vinculados. Disponibilizar leitura estruturada, compacta e visual pelo MCP/CLI e visualizador.

**Non-Goals:** criar um novo harness, reescrever o KG inteiro ou introduzir dependência operacional de um provedor de LLM próprio. Nenhuma funcionalidade obrigatória da fase 0 é adiada.

## Decisions

1. TOON canônico é uma decisão proposta para esta fase: validar codec e round-trip antes de fixar versão; representação interna tipada, parser estrito, limites e serialização determinística. Não confundir TOON com YAML; documentar subconjunto ou dependência aprovada compatível com a stack existente, sem parser improvisado permissivo.

2. Guardar change.toon e canvas.json em data/<projeto>/changes/<id>/ com histórico e manifesto de revisão; specs vigentes usam o mesmo modelo normativo e serialização definida. Progresso é metadado operacional versionado separado da revisão normativa.

3. Reutilizar canvas_dsl, canvas_diff, renderizador e padrões visuais. Blocos normativos são renderizados por referência aos IDs e conteúdo canônico; narrativa livre pode explicar, mas não criar requisitos. A validação exige cobertura de todos os itens normativos e detecta referências inválidas/desatualizadas; não promete provar equivalência semântica de prosa arbitrária.

4. A geração da narrativa é responsabilidade do agente na skill; o núcleo valida, resolve e persiste o par em transação recuperável. Hash vincula a revisão; regenerar só a apresentação não muda a semântica.

5. A UI deve apresentar Changes por projeto, estado, revisão, objetivo, escopo, before/after, requisitos/cenários, decisões, impacto, tarefas e evidências quando disponíveis. Integrar ciclo obrigatório de UI já existente.

## Risks / Trade-offs

- Codec TOON e ganho de tokens devem ser medidos em fixtures reais; não prometer economia universal.
- Canvas inválido ou obsoleto bloqueia aprovação da revisão apresentada, sem apagar o último Canvas válido.

## Migration Plan

Implementar incrementalmente respeitando as dependências. Manter APIs existentes compatíveis, usar fixtures e dados descartáveis e não alterar dados de projetos reais sem autorização. O cutover definitivo pertence a `kg-openspec-migration`.
