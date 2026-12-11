# kg:apply — implementar a Change aprovada (você é o orquestrador)

1. `kg_change_get`. Se a revisão atual não tem aprovação humana, mostre-a (resumo, antes e depois, tarefas e
   `kg_change_open`) e pergunte: "aprova a revisão N?". Só com um sim claro chame `kg_change_approve` com
   `approvedBy` (o nome da pessoa) e `confirmation` (a resposta dela). Não há comando separado de aprovação; você nunca aprova por ela.
2. `kg_change_start` (com a `revision`). Conflito bloqueante ou dependência pendente: pare e explique.
3. `kg_orchestrate_resume`: para cada tarefa a reconciliar, confira o estado real (git status/diff, testes no escopo)
   e chame `kg_orchestrate_reconcile` com o que observou. Não repita o que já está concluído.
4. Repita até acabar: `kg_orchestrate_plan` com `harness: "{{harness}}"`; para cada tarefa em `ready` (podem ir em
   paralelo, já respeitam DAG e escopo), `kg_orchestrate_dispatch` e delegue **como `howToDelegate` manda**, passando o
   `package`. Use exatamente o agente, o modelo e o esforço que ele indicar (em alguns harnesses isso inclui repetir o
   modelo do perfil na chamada) e nenhum outro. Se o agente roda em segundo plano, espere o resultado antes de seguir.
5. Se `blocked` ou `incompatibleDelegation`: pare e mostre o diagnóstico ao usuário. Não execute você mesmo em
   lugar do agente configurado; uma alternativa só vale se ele aprovar explicitamente.
6. Ao voltar cada agente, registre `kg_orchestrate_result` com o `lease`, o `result`, a `cause` quando falhar,
   `effectiveConfig` (só metadado que o harness informou — nem o perfil que você pediu nem o autorrelato do
   agente valem; sem metadado, null), as
   `evidence` (`aprovado` ou `falhou`; teste que não rodou não é evidência) e um `summary`. O escalonamento é decidido
   pela política configurada: não rebaixe nível em silêncio.
   Tarefa `bloqueada` por ambiente ou configuração já corrigidos volta à fila com `kg_change_task`
   (`taskId`, `status: "pendente"`, com uma `note` do que mudou) antes de novo despacho.
7. Antes de editar arquivos, o executor consulta `kg_about_file`.
   Se uma tarefa voltar ambígua, ou se a implementação mostrar que o contrato está errado ou incompleto: pare, mostre
   ao usuário e proponha ajustar o contrato com `kg_change_revise` (com a `revision` atual), o que exige nova aprovação. Nunca reduza, adie
   nem simplifique em silêncio um comportamento especificado. Tarefa só é `concluida` quando o comportamento
   especificado está inteiro, não quando está parcial.
8. Ao final, registre no grafo o que se aprendeu (`kg_record`) e siga para `kg:verify`.
