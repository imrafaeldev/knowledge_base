## Context

Canvases têm armazenamento, validação, revisão otimista, desatualização e índice (`/canvas/indice.json`) prontos. O leitor guarda progresso local (checklist, seções lidas, "continuar de onde parou"). O espaço de trabalho abre canvas encaixado (`#c=<id>&secao=`) e foca nós.

## Goals / Non-Goals

**Goals:** trilhas com o mínimo de infraestrutura nova; condução clara para quem lê.

**Non-Goals:** trilhas personalizadas por pessoa; avaliação de aprendizado; ramificações na trilha.

## Decisions

1. **Trilha é um canvas** (campo `trilha`), não um tipo de arquivo novo: herda armazenamento, revisões, autoria, busca, desatualização e ferramentas MCP sem nada novo para os agentes aprenderem. Alternativa descartada: `data/<projeto>/trilhas/*.json` com ferramentas próprias.
2. **Introdução obrigatória por blocos normais** (a regra de "ao menos um bloco" continua valendo), para que a trilha explique para quem ela é.
3. **Condutor sobreposto ao espaço de trabalho**, não página própria: cada passo usa as telas existentes (canvas encaixado, grafo focado).
4. **Progresso local** (localStorage com try/catch), coerente com o leitor e com o kg ser só leitura para pessoas.
5. **Sem trilha dentro de trilha**: evita ciclos e condução confusa.

## Risks / Trade-offs

- [Trilhas envelhecem quando canvases mudam] → desatualização automática e indicação por passo; a skill pede que o agente que remove ou reestrutura um canvas atualize as trilhas que o usam (`canvas_listar` mostra quem referencia).
