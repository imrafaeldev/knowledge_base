## MODIFIED Requirements

### Requirement: Servidor local sem dependências externas
The system SHALL offer a command that serves the viewer and `knowledge/graph.json` at `http://127.0.0.1:<port>`, with configurable port defaulting to 8765. The viewer MUST work offline, with no build step and no fetching of internet resources.

#### Scenario: Iniciar visualizador
- **WHEN** the user runs the serve command
- **THEN** the terminal shows the local URL, and the page loads the current graph

#### Scenario: Porta ocupada
- **WHEN** the default port is in use
- **THEN** the command fails with a clear message and suggests the port option

### Requirement: Renderização interativa
The viewer SHALL draw the graph with a force layout, where the distance between nodes reflects edge `proximity`. Each node `type` has its own color, and each consolidation `level` has a distinct border. The viewer SHALL allow zoom, drag and centering on a node.

#### Scenario: Diferenciação visual de estado
- **WHEN** the graph contains `active`, `expired`, `suspect` and `deprecated` nodes
- **THEN** each status is visually distinguishable, with a legend explaining the code, and `deprecated` is hidden by default

### Requirement: Painel de detalhes
When selecting a node or an edge, the viewer SHALL display: title, type, summary, details rendered as Markdown, tags, sources (with repo, path and lines), the lifecycle block (level, stable sequence, validated at, next review, status and history) and the list of incoming and outgoing relations with description and proximity. Each relation is clickable, to navigate to the neighbor node.

#### Scenario: Navegação pelo painel
- **WHEN** the user selects `service:enginex-wallet` and clicks the `publishes → event:wallet-debited` relation
- **THEN** the viewer selects and centers the event node, and the panel shows its details

### Requirement: Rotas de canvas somente leitura
The viewer server SHALL serve `GET /canvas/index.json` (summary of each project canvas: `id`, `title`, `description`, `tags`, `revision`, `updatedAt`, `updatedBy`, `nodes`, `state` plus summary fields from the other capabilities) and `GET /canvas/<id>.json` (the full document), always without cache. An invalid or missing id MUST answer 404 without exposing disk paths. Writes keep being refused with 405.

#### Scenario: Canvas inexistente
- **WHEN** the browser requests `/canvas/../graph.json` or `/canvas/not-found.json`
- **THEN** the server answers 404

#### Scenario: Índice reflete gravações sem reiniciar
- **WHEN** an agent creates a canvas while the server is running
- **THEN** the next read of `/canvas/index.json` already includes it
