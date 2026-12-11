# Revisar um canvas

Confira se o canvas continua dizendo a verdade:

1. O resource anexado traz o canvas atual (com a revisão) e os nós que ele cita.
2. Corrija o que mudou: `canvas_get` para os detalhes, `canvas_diff` para ver o que cada revisão mudou.
3. Desatualizado (fonte ou nó mudou)? Ajuste o conteúdo e atualize com `review: true` (e a `revision` atual).
4. Fontes citadas em código: confira o trecho antes de manter a afirmação.
5. Ao final, `canvas_validate` com `strict: true`; o estado do canvas (`canvas_get`, depois de `kg_maintenance`) deve voltar a `atual`.

Nunca apague o trabalho de outro agente: `CANVAS_REVISAO_CONFLITANTE` traz o resumo do que mudou desde a sua
revisão e os autores — reaplique por cima da versão atual.
