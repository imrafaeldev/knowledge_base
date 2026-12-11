## Purpose

Mostrar a quem consulta o kg, numa única página, tudo que uma tarefa produziu, e dar aos agentes um relatório em Markdown com o mesmo conteúdo para publicar fora do kg.

## ADDED Requirements

### Requirement: Dados consolidados da tarefa
O sistema SHALL montar, para uma tarefa, a partir dos nós e canvases com a tag `tarefa-<id>`: período (primeira e última data de criação ou atualização), autores distintos, contagens por tipo de nó; grupos `decisoes` (tipo `decisao`), `regrasEFluxos` (`regra-negocio`, `fluxo`, `runbook`), `conhecimento` (demais tipos); `canvases` da tarefa; `pendentes` (itens da tarefa com status efetivo `vencido` ou `suspeito`); e o recorte (nós da tarefa e arestas entre eles). Nós obsoletos MUST ficar fora dos grupos e aparecer apenas numa contagem. Se o grafo tiver registro de tarefas, os dados MUST incluir estado e sínteses. Uma tarefa sem itens MUST resultar em erro com a lista de tarefas existentes.

#### Scenario: Dados da IE-582
- **WHEN** o servidor recebe `/tarefa/ie-582.json`
- **THEN** devolve período, autores, os grupos com os nós da tarefa, os canvases `ie582-*` e os pendentes

#### Scenario: Tarefa inexistente
- **WHEN** a tarefa pedida não tem nenhum item
- **THEN** a resposta é um erro que lista as tarefas existentes

### Requirement: Página e índice de tarefas
O visualizador SHALL ter a página `tarefa.html?t=<id>`, só leitura, com cabeçalho (período, autores, contagens e estado, quando houver), uma seção por grupo com título e resumo de cada nó, a lista de canvases, os pendentes com o status e o recorte do grafo da tarefa. Cada nó MUST abrir focado no grafo e cada canvas no espaço de trabalho. Sem parâmetro, a página SHALL listar todas as tarefas do projeto ordenadas pela última atividade. O cabeçalho do visualizador e a seção "Tarefa" dos filtros MUST levar a essas páginas.

#### Scenario: Abrir a tarefa a partir dos filtros
- **WHEN** a pessoa escolhe a tarefa `ie-582` na seção "Tarefa" e clica em "Ver página da tarefa"
- **THEN** a página da tarefa abre com os grupos, canvases e pendentes

#### Scenario: Índice
- **WHEN** a pessoa abre `tarefa.html` sem parâmetro
- **THEN** vê todas as tarefas, a mais recente primeiro, com contagens de nós e canvases

### Requirement: Relatório em Markdown
O sistema SHALL gerar um relatório Markdown da tarefa (`kg_tarefa_relatorio`, `kg tarefa relatorio`, e a rota `/tarefa/<id>.md`), com título, período e autores, os grupos (título, resumo e fonte principal de cada nó), os canvases com link, os pendentes e links para a página da tarefa no visualizador. O relatório MUST ser texto Markdown sem HTML, e a página da tarefa MUST oferecer "Copiar Markdown" com exatamente esse conteúdo.

#### Scenario: Agente publica no PR
- **WHEN** um agente pede `kg tarefa relatorio ie-582`
- **THEN** recebe um Markdown com as decisões, os canvases e os pendentes da tarefa, pronto para colar no PR

#### Scenario: Mesmo conteúdo na página
- **WHEN** a pessoa clica em "Copiar Markdown" na página da tarefa
- **THEN** a área de transferência recebe o mesmo texto que a CLI devolve
