## Context

Os blocos `visual` de gráficos (`canvas_visuais.PADROES`) aceitam `categorias`/`series` digitadas. O bloco `grafo` já é resolvido no leitor a partir do `graph.json` carregado; o mesmo caminho serve para medições. A busca já tem o precedente de lógica duplicada em Python e JS com fixture de paridade.

## Goals / Non-Goals

**Goals:** um único lugar para cada número; gráficos que se atualizam sozinhos; consulta útil para agentes (variação, melhor valor).

**Non-Goals:** banco de séries temporais; ingestão automática de CI (o agente registra o que mediu); estatística além de último/variação/melhor.

## Decisions

1. **Medições dentro dos nós**, não num arquivo separado: herdam a fonte, a tarefa e a obsolescência do nó; a escrita continua atômica no `graph.json`. Volume estimado (centenas de pontos) não pesa.
2. **`alvo` separado do nó portador:** o nó de benchmark carrega as medições de vários serviços; a consulta indexa por alvo. Padrão = o próprio nó para o caso simples.
3. **Chave de idempotência** `(metrica, alvo, em, ambiente, condicoes)`: reenvios de agente corrigem em vez de duplicar.
4. **Resolução no leitor com paridade:** a função de consulta existe em `medicoes.py` e em `knowledge/viewer/medicoes.js` (ou dentro de `graficos.js`), verificada por uma fixture compartilhada, como `tests/fixtures/kg_busca.json`.
5. **Catálogo obrigatório** (sem catálogo, nenhuma medição é aceita): sem ele, cada agente inventa uma chave (`duracao`, `tempo-suite`, `suite_s`) e as séries nunca se juntam.

## Risks / Trade-offs

- [Catálogo vazio bloqueia o primeiro uso] → o erro de métrica desconhecida traz a dica de declarar a métrica no schema; a mudança `minerar-apelidos-sinonimos` já prevê agentes editando o schema dos dados, e aqui `kg_metricas` (adicionar/listar) segue o mesmo padrão.
- [Comparar medições de condições diferentes] → a consulta devolve `condicoes` de cada ponto e aceita filtrar por elas; o gráfico mostra as condições no detalhe do ponto.

## Migration Plan

Opcional e manual: um agente pode migrar os números dos canvases `change-benchmark-testes-*` para medições e trocar os blocos por consultas; não faz parte desta mudança.
