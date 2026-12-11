## Context

`modelo.adicionar_no` só rejeita id repetido. O motor de busca (`busca.py`) já tem normalização, radicalização PT/EN e distância de edição, reaproveitáveis para similaridade sem dependências.

## Goals / Non-Goals

**Goals:** barrar a duplicata óbvia na criação; dar ao agente um caminho de correção (fusão) sem perder histórico.

**Non-Goals:** detectar contradições entre nós diferentes; similaridade semântica por embeddings (ver `busca-hibrida-semantica`).

## Decisions

1. **Métrica:** cosseno entre vetores de radicais com pesos por campo (título e apelidos 3, resumo 1), mais bônus de 0.1 quando os slugs têm distância de edição ≤ 3. Rápida para centenas de nós (O(n) por criação). Alternativa BM25 descartada: não é simétrica nem limitada a [0,1].
2. **Tipos compatíveis:** compara-se dentro do mesmo tipo e entre `conceito`↔`pesquisa`↔`decisao` (onde a confusão acontece); `servico` só com `servico`.
3. **Recusa, não aviso, acima de 0.85:** como o operador é um agente, um erro com `codigo`/`dica` é o sinal mais confiável de que ele precisa mudar de ação. `distinto_de` é a válvula para falso positivo.
4. **Fusão preserva o absorvido como obsoleto** (não apaga), mantendo o histórico e permitindo que links e canvases antigos resolvam pelo `fundidoEm`.
5. **Canvases não são reescritos pela fusão:** reescrever exigiria revisão otimista em nome do sistema; marcar como desatualizado deixa o próximo agente leitor ajustar.

## Risks / Trade-offs

- [Falso positivo em nós curtos e genéricos] → limiar alto, comparação só entre tipos compatíveis e calibração com `tests/apoio` sobre o enginex.
- [Fusão errada] → reversível em parte: o absorvido continua no arquivo; uma operação de desfazer fica fora de escopo, mas o histórico registra as arestas movidas na nota.
