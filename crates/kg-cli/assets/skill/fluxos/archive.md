# kg:archive — consolidar a Change verificada

Diga qual Change e qual revisão vai arquivar. Se o pedido não disser e houver mais de uma verificada, pergunte.

1. `kg_change_get` e `kg_change_conformance`: a revisão aprovada precisa estar verificada, com as tarefas
   obrigatórias concluídas e sem conflito bloqueante.
2. `kg_change_simulate` para mostrar como as specs ficam; confirme com o usuário se algo surpreender.
3. `kg_change_archive` com a `revision`. Repetir é seguro. Baseline divergente exige `kg_change_rebase` (decisão
   explícita por delta), nova aprovação e nova verificação.
4. Consolide o conhecimento: registre no grafo (`kg_record`) o que passou a ser fato observado, ligue aos
   requisitos pelas fontes e, se a Change tinha tarefa do kg, encerre-a com `kg_task_close`.
5. `kg_drift` para conferir que o consolidado bate com o código.
6. Resuma: specs alteradas, requisitos adicionados, modificados, removidos e renomeados, o que foi registrado no grafo
   e o drift encontrado. Drift não se corrige reescrevendo a spec: é achado para uma nova Change.
