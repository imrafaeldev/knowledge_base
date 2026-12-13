# kg:verify — comprovar, cenário a cenário

Este fluxo comprova; não corrige código nem edita o contrato. Se o pedido não disser qual Change verificar e houver
mais de uma candidata, pergunte qual.

1. `kg_change_conformance`: cada cenário está `aprovado`, `falhou`, `nao-verificado` ou `desatualizado`.
   Prova com fonte alterada/removida deixa o cenário `desatualizado` até ser refeita ou superada por prova
   válida registrada depois (por exemplo, o comando novo após renomear arquivos); a superada aparece com
   `superada: true`.
2. Para o que não está aprovado, produza prova real:
   - teste: rode pela CLI, que grava comando, saída e código de saída:
     `kg change evidence <id> --revision N --scenario <ref> --environment local --source codigo:<repo>:<arquivo> --run -- <comando>`
     (ou registre com `kg_change_evidence` o comando que você rodou e o resultado observado);
   - inspeção: `tipo: inspecao` com fontes (arquivo e linhas) e justificativa;
   - sem como provar: diga isso. Uma exceção só existe com justificativa e aprovação explícita do usuário
     (`tipo: excecao`, `aprovadoPor`, `confirmacao`, dentro do objeto `evidence`) e continua aparecendo como cenário sem prova.
3. Código divergente da spec é achado, não motivo para reescrever a spec. `kg_drift` mostra divergências vigentes.
4. `kg_change_verify` (com a `revision`). Reprovou: devolva as tarefas para implementação, não force.
5. Teste que passou não prova o que ele não exercita: aponte ao usuário o que depende de revisão humana.
6. Resuma: cenários aprovados, falhos, sem prova e exceções. Se a Change foi verificada, o próximo passo é
   `kg:archive`, quando o usuário pedir.
