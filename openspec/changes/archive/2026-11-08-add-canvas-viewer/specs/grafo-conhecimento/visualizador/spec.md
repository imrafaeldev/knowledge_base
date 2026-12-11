## ADDED Requirements

### Requirement: Rotas de canvas somente leitura
O servidor do visualizador SHALL servir `GET /canvas/indice.json` (resumo de cada canvas do projeto: `id`, `titulo`, `descricao`, `tags`, `revisao`, `atualizadoEm`, `atualizadoPor`, `nos`, `estado` e os campos de resumo das demais capacidades) e `GET /canvas/<id>.json` (o documento completo), sempre sem cache. Um id inválido ou inexistente MUST responder 404 sem expor caminhos do disco. Escritas continuam recusadas com 405.

#### Scenario: Canvas inexistente
- **WHEN** o navegador pede `/canvas/../graph.json` ou `/canvas/nao-existe.json`
- **THEN** o servidor responde 404

#### Scenario: Índice reflete gravações sem reiniciar
- **WHEN** um agente cria um canvas com o servidor no ar
- **THEN** a próxima leitura de `/canvas/indice.json` já o inclui

### Requirement: Canvases do nó no inspector
Ao selecionar um nó que é citado por algum canvas, o inspector do grafo SHALL mostrar a seção "Canvases" com o título, o estado e um link para cada canvas, e um link para a galeria filtrada pelo nó. Para nós sem canvas, o inspector MUST permanecer como antes. A paleta de comandos SHALL ter a ação "Abrir canvases".

#### Scenario: Nó sem canvas
- **WHEN** o projeto não tem canvases
- **THEN** o inspector e o resto do visualizador ficam idênticos ao comportamento anterior
