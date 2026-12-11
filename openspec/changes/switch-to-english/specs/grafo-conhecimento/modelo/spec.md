## MODIFIED Requirements

### Requirement: Arquivo único e canônico do grafo
The graph SHALL be persisted in `knowledge/graph.json` at the workspace root as a single JSON document with the fields `schemaVersion`, `generatedAt`, `nodes` and `edges`. The file MUST be serialized deterministically (sorted keys, nodes and edges sorted by `id`, fixed indentation, one item per block) so git diffs and merges stay readable.

#### Scenario: Serialização estável
- **WHEN** the graph is loaded and saved again with no changes
- **THEN** the content of `knowledge/graph.json` is byte-for-byte identical to the original

#### Scenario: Grafo inexistente
- **WHEN** a read operation runs and `knowledge/graph.json` does not exist
- **THEN** the operation treats the graph as empty and reports that no knowledge has been recorded yet

### Requirement: Estrutura de nó
Each node MUST have a unique `id` in the format `<type>:<kebab-case-slug>`, `type`, `title`, `summary` (up to 280 characters), `details` (Markdown, optional), `tags` (list), `sources` (list, at least one) and the `lifecycle` metadata block. The `type` MUST belong to the vocabulary defined in `knowledge/schema.json`. The initial vocabulary is: `service`, `module`, `file`, `concept`, `business-rule`, `flow`, `endpoint`, `event`, `table`, `decision`, `research`, `runbook`.

#### Scenario: Nó válido aceito
- **WHEN** an agent adds a `business-rule:withdraw-requires-approved-kyc` node with title, summary and one source
- **THEN** the node is stored with the initialized `lifecycle` block, and the operation returns the `id`

#### Scenario: Tipo desconhecido rejeitado
- **WHEN** an agent tries to add a node with a `type` outside the vocabulary
- **THEN** the operation fails without changing the graph and lists the valid types

#### Scenario: Id duplicado
- **WHEN** an agent tries to add a node whose `id` already exists
- **THEN** the operation fails and indicates the node should be updated instead of recreated

### Requirement: Estrutura de aresta com descrição obrigatória
Each edge MUST have a deterministic `id` (`<source>|<type>|<target>`), `source`, `target`, `type`, non-empty `description`, `proximity` (number between 0 and 1, where 1 is closest), `sources` and the `lifecycle` block. The `type` MUST belong to the relation vocabulary in `knowledge/schema.json`. The initial vocabulary is: `depends-on`, `calls`, `publishes`, `consumes`, `persists-in`, `implements`, `applies-rule`, `documented-in`, `part-of`, `exposes`, `decided-by`, `replaces`, `related-to`.

#### Scenario: Aresta sem descrição rejeitada
- **WHEN** an agent tries to create an edge without `description` or with an empty description
- **THEN** the operation fails without changing the graph

#### Scenario: Aresta para nó inexistente rejeitada
- **WHEN** the `source` or `target` of an edge does not exist in the graph
- **THEN** the operation fails and reports which endpoint is missing

#### Scenario: Proximidade padrão
- **WHEN** an edge is created without `proximity`
- **THEN** it receives the default value 0.5

### Requirement: Busca textual
The system SHALL offer term search over `id`, `title`, `summary`, `details`, `tags` and edge `description`, case- and accent-insensitive. Search SHALL return results ordered by relevance and accept filters by `type`, `tag`, `repo` and `status`. By default, search MUST exclude nodes with status `deprecated`.

#### Scenario: Busca sem acento encontra termo acentuado
- **WHEN** the agent searches `withdraw kyc`
- **THEN** the `business-rule:withdraw-requires-approved-kyc` node appears among the results, with its lifecycle status

#### Scenario: Saída para agentes
- **WHEN** search runs with JSON output
- **THEN** each result carries `id`, `type`, `title`, `summary`, `status` and `expired` (boolean)
