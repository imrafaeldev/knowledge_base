## Purpose

Dar às tarefas um fim explícito no grafo, em que o material intermediário que elas produziram é substituído por poucos nós de síntese duráveis, sem perder histórico.

## ADDED Requirements

### Requirement: Registro de tarefas
O grafo SHALL manter um registro `tarefas` com, para cada tarefa, `estado` (`aberta` ou `encerrada`), `abertaEm`, `encerradaEm` e `sinteses`. A primeira gravação de nó ou canvas com uma tarefa ainda não registrada MUST registrá-la como `aberta`. Gravar com uma tarefa `encerrada` MUST ser aceito, com um aviso que sugere abrir uma tarefa nova se o trabalho for uma continuação.

#### Scenario: Tarefa aberta implicitamente
- **WHEN** um agente cria o primeiro nó com `tarefa: ie-600`
- **THEN** o registro passa a ter `ie-600` com estado `aberta` e `abertaEm` igual ao instante da gravação

#### Scenario: Gravação em tarefa encerrada
- **WHEN** um agente grava um nó com `tarefa: ie-582` já encerrada
- **THEN** o nó é gravado e a resposta traz o aviso

### Requirement: Dossiê da tarefa
O sistema SHALL devolver o dossiê de uma tarefa: os nós marcados com ela, agrupados por tipo; para cada nó, se ele tem arestas para nós fora da tarefa (`referenciadoDeFora`) e se é candidato a absorção (tipo `pesquisa` ou `conceito`, sem arestas de tipo específico para fora da tarefa); os canvases com a tag da tarefa; e a lista deduplicada das fontes dos nós. O dossiê MUST ser só leitura.

#### Scenario: Dossiê da IE-582
- **WHEN** o agente pede o dossiê de `ie-582`
- **THEN** recebe os nós por tipo, os candidatos a absorção marcados, os canvases `ie582-*` e as fontes reunidas, sem alteração no grafo

### Requirement: Encerramento com consolidação
O encerramento SHALL receber um ou mais nós de síntese (com tipo, título, resumo e detalhes escritos pelo agente) e a lista de nós a absorver, e aplicar numa única escrita atômica: criar as sínteses com a tag da tarefa e a união das fontes dos absorvidos (mais as fontes próprias informadas); ligar cada síntese aos nós da tarefa que permanecem e aos nós externos que se ligavam aos absorvidos, preservando a descrição original da aresta; marcar cada absorvido como `obsoleto` com `consolidadoEm: <síntese>`; e registrar a tarefa como `encerrada` com as sínteses. Um nó referenciado de fora por aresta de tipo específico MUST NOT ser absorvido; a operação MUST falhar sem alterar o grafo e indicar o nó. Encerrar sem síntese MUST ser permitido apenas quando nenhum nó é absorvido.

#### Scenario: Encerrar a investigação com uma decisão
- **WHEN** o agente encerra `ie-582` com a síntese `decisao:otimizacoes-de-suites-adotadas` e absorve 8 nós `pesquisa`
- **THEN** a decisão é criada com as fontes dos 8, os 8 ficam `obsoleto` com `consolidadoEm` apontando para ela, as arestas externas dos absorvidos passam a sair da decisão, e a tarefa fica `encerrada`

#### Scenario: Absorver nó do qual outros dependem
- **WHEN** a lista de absorção inclui um nó que `servico:enginex-wallet` `aplica-regra`
- **THEN** o encerramento falha sem alterar o grafo e indica o nó e a aresta

### Requirement: Nós absorvidos fora do caminho
Nós com `consolidadoEm` MUST ficar fora da busca e da vizinhança padrão, como os obsoletos, e `kg_mostrar` de um nó absorvido SHALL indicar a síntese que o substitui.

#### Scenario: Busca depois da consolidação
- **WHEN** um agente busca termos que casavam com um nó absorvido e com a síntese
- **THEN** só a síntese aparece, a menos que a busca inclua obsoletos
