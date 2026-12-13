# kg:propose — criar uma Change em TOON + Canvas

Este fluxo só planeja. Não edite código nem specs e não comece a implementação na mesma resposta, mesmo que o pedido
diga "implemente" ou "corrija": isso não vale para cá. Implementar é `kg:apply`, depois da aprovação e num novo pedido.

1. Entenda o pedido. Sem pedido claro, pergunte o que mudar, sem oferecer opções prontas. Ambiguidade que muda escopo,
   comportamento observável, compatibilidade ou critérios de aceite: pergunte antes de criar a Change. Detalhe menor:
   assuma o razoável e registre a suposição em `decisoes`.
2. Contexto: `kg_context`, `kg_spec_list`/`kg_spec_get` e `kg_change_list`. Se já existe Change ativa sobre o
   mesmo assunto, mostre-a e pergunte se o usuário quer revisá-la (`kg_change_revise`) ou criar outra.
3. Leia as fontes antes de escrever: o código, os testes e a configuração que a mudança toca (`kg_about_file` em
   cada arquivo) e confirme o que o kg trouxer suspeito, vencido ou divergente (`kg_drift`). Fonte indisponível:
   diga a limitação e pergunte se ela afeta o plano. No contrato, separe o comportamento observado do que é suposição
   e do que é proposta. Conflito com spec vigente se mostra ao usuário, não se decide em silêncio.
4. Escreva o contrato (`change.toon`, ou o mesmo objeto em JSON) com todos os campos: `id`, `titulo`, `motivacao`,
   `objetivo`, `escopo`, `naoObjetivos`, `design`, `decisoes`, `deltas` e `tarefas`.
   - deltas: `{id, capacidade, operacao: adicionar|modificar|remover|renomear, requisito, nome?, novoNome?, motivo?,
     conteudo: {enunciado com SHALL/MUST/DEVE, cenarios: [{id, nome, passos: ["WHEN ...", "THEN ..."]}], nos, fontes,
     depende}}`. `modificar` leva o requisito completo; cenário vigente que sai vai em `cenariosRemovidos`.
   - tarefas: `{id, titulo, depende, escopo: [caminhos que a tarefa edita], cenarios: [capacidade#requisito#cenario],
     criterios}`. Escopo preciso permite executar em paralelo; sem escopo a tarefa roda sozinha. A descoberta é
     feita agora: nada de tarefa genérica do tipo "explorar o código" ou "planejar". O que ficar em aberto vira tarefa
     com a pergunta específica.
5. Classifique cada tarefa: `classifications = {"<id>": {criterios: {risco, ambiguidade, alcance, concorrencia,
   criticidade, testabilidade}, justificativa}}` (0 a 3). O nível vem do risco e da estrutura, nunca do tamanho do
   texto: simples (local e reversível), medio (convencional), alto (integra vários componentes), complexo
   (arquitetura, invariantes críticas, concorrência, migração delicada).
6. `kg_change_create` (`contract` + `classifications`). Corrija pelos `codigo`, `caminho` e `dica` de cada erro.
7. Apresentação: o canvas padrão já referencia todos os itens. Para explicar melhor, publique uma narrativa com
   `kg_change_publish_canvas` (`narrative`, com blocos comuns); a narrativa explica, não cria requisitos.
8. `kg_change_validate` e trate `problemas` e `conflitos`. `kg_change_impact` para o impacto e as lacunas (o
   validar não traz impacto). Depois, `kg_change_propose`.
9. Apresente ao usuário: objetivo, antes e depois, cenários, decisões e suposições, tarefas com nível e motivo,
   impacto e lacunas, e a URL de `kg_change_open`. Pergunte se ele quer ajustar algo (inclusive níveis) ou aprovar
   a revisão N. Se ele aprovar aqui mesmo, registre com `kg_change_approve` (`approvedBy` = a pessoa,
   `confirmation` = a resposta dela). Nunca aprove por ele. Resposta a uma pergunta de design não é aprovação.
10. Pare aqui. O próximo passo é `kg:apply`, quando o usuário pedir.

Refinar é `kg_change_revise` com a `revision` atual; mudar o conteúdo invalida a aprovação anterior.
