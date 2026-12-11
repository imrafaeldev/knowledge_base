## Why

Tarefas longas (IE-582, os benchmarks de testes) deixam no grafo dezenas de nós `pesquisa` e `conceito` intermediários: hipóteses, medições parciais e passos de investigação. Depois que a tarefa termina, esse andaime continua competindo na busca com o conhecimento que ficou, vence sem revisão (358 itens vencidos no enginex) e obriga o próximo agente a ler dez nós para extrair uma conclusão. Falta um momento explícito em que a tarefa se encerra e seu resultado vira poucos nós duráveis.

## What Changes

- As tarefas passam a ter um **registro** no grafo (`tarefas`: estado `aberta` ou `encerrada`, datas, nós de síntese). Uma tarefa é aberta implicitamente na primeira gravação com `tarefa`.
- `kg_tarefa_dossie <id>` (CLI `kg tarefa dossie`) devolve o material para consolidar: os nós da tarefa por tipo, quais só se ligam dentro da tarefa (candidatos a absorver), quais são referenciados de fora (devem ficar), os canvases da tarefa e as fontes reunidas.
- `kg_tarefa_encerrar` (CLI `kg tarefa encerrar`) recebe do agente os **nós de síntese** (uma `decisao`, um `fluxo` ou um `conceito` que resumem o que se aprendeu) e a lista de nós a **absorver**, e faz numa escrita atômica: cria as sínteses com a união das fontes dos absorvidos, liga cada síntese aos nós mantidos, marca os absorvidos como `obsoleto` com `consolidadoEm` e registra a tarefa como encerrada.
- Nós absorvidos continuam no arquivo (histórico), saem da busca padrão e redirecionam para a síntese em `kg_mostrar`.
- Gravar com uma `tarefa` encerrada é aceito, mas devolve um aviso (o trabalho pode ser uma continuação que merece tarefa nova).

## Capabilities

### New Capabilities

- `grafo-conhecimento/consolidacao`: ciclo de vida das tarefas no grafo e consolidação do que elas produziram em nós de síntese.

### Modified Capabilities

(nenhuma)

## Impact

- `graph.json`: nova chave de topo opcional `tarefas`; `validar_grafo` passa a conferi-la. Nós: campo opcional `consolidadoEm`.
- `scripts/kglib/modelo.py`, novo `scripts/kglib/tarefas.py`, `scripts/kglib/servico.py`, `scripts/kglib/mcp.py`, `scripts/kg.py`, `scripts/kglib/busca.py` (busca ignora absorvidos como já ignora obsoletos).
- Skill: novo passo "ao encerrar a tarefa".
- Testes: novo `tests/test_kg_tarefas.py`.
