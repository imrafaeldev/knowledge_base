## Context

Superar OpenSpec desde a fase 0 exige rastrear impacto e conflitos antes de implementar, além de verificar por evidências se código e requisitos correspondem. O grafo existente oferece fontes, relações e suspeita propagada.

Dependências: kg-specifications-changes; kg-dual-representation para apresentação humana.

## Goals / Non-Goals

**Goals:** Calcular impacto por requisitos e vínculos com nós, serviços, módulos, endpoints, eventos, tabelas e fontes. Detectar conflitos estruturais entre Changes ativas e suspeitas semânticas explicáveis; exigir resolução explícita de conflitos bloqueantes. Rastrear requisito/cenário → implementação → evidências/testes, registrar execução e revisão avaliada. Detectar divergências, fontes alteradas e lacunas; impedir arquivo de mudanças sem conformidade verificável.

**Non-Goals:** criar um novo harness, reescrever o KG inteiro ou introduzir dependência operacional de um provedor de LLM próprio. Nenhuma funcionalidade obrigatória da fase 0 é adiada.

## Decisions

1. Construir análise determinística sobre IDs, deltas, dependências tipadas, fontes e grafo; distinguir impacto direto, transitivo, inferido e desconhecido. Limitar profundidade configurável, registrar caminho e motivo de cada resultado.

2. Conflitos de baseline, operações incompatíveis, remoções de dependências e identidade duplicada são bloqueantes. Sobreposição de arquivos e similaridade de texto são sinais para revisão, não prova automática de contradição; registrar resolução e ator.

3. Evidência associa cenário/requisito, revisão normativa, ambiente, arquivo/linhas, hash ou commit e comando/resultado de teste quando aplicável. Verificação pode ser automatizada ou manual justificada, mas ausência de prova não vira aprovação.

4. Reutilizar fontes, sobre_arquivo, ciclo, extração, contexto e diário. Mudança na fonte relevante ou na revisão normativa invalida a verificação até reavaliação; não modificar a spec para coincidir com código divergente.

5. Expor matriz de rastreabilidade, relatório de impacto e conformidade em MCP/CLI e Canvas; manter operações de leitura sem efeitos normativos.

## Risks / Trade-offs

- Grafo incompleto não garante análise exaustiva; lacunas são explícitas.
- Não confundir teste aprovado com prova de todos os requisitos; revisão humana permanece necessária para evidências não automatizáveis.

## Migration Plan

Implementar incrementalmente respeitando as dependências. Manter APIs existentes compatíveis, usar fixtures e dados descartáveis e não alterar dados de projetos reais sem autorização. O cutover definitivo pertence a `kg-openspec-migration`.
