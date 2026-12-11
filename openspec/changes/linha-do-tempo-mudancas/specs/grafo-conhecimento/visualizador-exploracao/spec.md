## ADDED Requirements

### Requirement: Modo Mudanças
O visualizador SHALL oferecer o modo "Mudanças", com escolha de período (24 h, 7 dias, 30 dias ou desde uma data). No modo ativo, o grafo MUST marcar de forma distinta os nós criados, alterados e revalidados no período (por forma ou contorno, não só por cor) e atenuar os demais, e um painel MUST listar os eventos agrupados por dia, com operação, item, autor e tarefa. Clicar num evento MUST focar o item no grafo ou abrir o canvas. O período MUST ficar no estado da URL e sobreviver ao recarregamento. Sem eventos no período, o painel MUST dizer isso e o grafo MUST ficar sem atenuação.

#### Scenario: Ver o que os agentes fizeram ontem
- **WHEN** a pessoa ativa "Mudanças" com período 24 h
- **THEN** os nós tocados nas últimas 24 h ficam marcados por operação, o resto atenuado, e o painel lista os eventos por dia

#### Scenario: Compartilhar a visão
- **WHEN** a pessoa copia a URL com o modo ativo e a abre em outra aba
- **THEN** o visualizador abre no mesmo modo e período

#### Scenario: Período sem mudanças
- **WHEN** não há eventos nos últimos 30 dias
- **THEN** o painel informa que não houve mudanças e o grafo aparece normal
