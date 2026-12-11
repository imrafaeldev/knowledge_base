## Context

O OpenCanvas guarda o envelope `documentation` (inglês, muito granular: `bindings`, `visualPlan`, `phases` com `inputRefs`) e confia no agente para os hashes das fontes. O kg já calcula hash e commit de fontes locais e já sabe detectar mudança. O canvas do núcleo tem estado `atual|desatualizado` e revisões otimistas.

## Goals / Non-Goals

**Goals:**
- Um envelope menor, em pt-BR, que preserve o que dá valor ao deep: etapas, alegações qualificadas, níveis, ligações, cobertura e revisão que expira.
- Regras de revisão verificadas pelo kg, não declaradas pelo agente.

**Non-Goals:**
- Transação entre vários canvases: o índice e as páginas são gravados um a um; inconsistências aparecem como estado efetivo e no relatório.
- Executar modelos ou planejar o conteúdo: o kg valida e mede; o agente produz.

## Decisions

1. **Simplificação dos vínculos**: em vez de `bindings` separados, cada alegação tem `destinos`. O painel de evidências de uma seção mostra as alegações cujo destino aponta para ela. Alternativa: manter `bindings`. Rejeitada por duplicar informação que o agente precisaria manter coerente.

2. **Fontes do índice usam `fontes.normalizar` do kg**, que calcula hash e commit. O agente não envia `snapshot`. `kg canvas verificar` cobre as fontes do índice como as de qualquer canvas.

3. **Estado efetivo calculado na leitura** (`listar`, `/canvas/indice.json`, `deep`), não gravado: depende de outros arquivos e mudaria sem nenhuma escrita no índice.

4. **Revisão como transição do patch**: `atualizar` com `documentacao.estado = "revisado"` passa por `exigir_revisao(...)`, que lê as páginas do disco dentro da trava. Ao aceitar, o kg grava `documentacao.revisao.registro = {revisadoEm, revisaoIndice, paginas: {id: revisao}}`. Um patch posterior que envie `estado: "revisado"` de novo refaz o registro; um que envie `rascunho` limpa o registro.

5. **Regra de criação**: `criar` com `estado: revisado` é recusado (`DEEP_REVISAO_INCOMPLETA`), mesmo que tudo exista, para forçar o caminho rascunho → revisão.

## Risks / Trade-offs

- [Revisão desatualiza com qualquer edição de página, mesmo cosmética] → é o comportamento desejado: revisão é declaração auditável, não certificação; o relatório mostra o que mudou.
- [Coleções grandes no navegador] → limites: 64 páginas, 24 capítulos, 256 fontes, 512 alegações, 256 conceitos, 512 ligações.
