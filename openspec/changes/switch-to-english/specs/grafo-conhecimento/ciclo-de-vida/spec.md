## MODIFIED Requirements

### Requirement: Metadados de ciclo de vida
Every node and every edge MUST have a `lifecycle` block with `createdAt`, `validatedAt`, `nextReview` (ISO 8601 dates, UTC), `level` (integer from 0 to the max level), `stableSequence` (integer >= 0), `revisions` (total revisions), `status` and `history`. The `status` can be `active`, `expired`, `suspect` or `deprecated`. The `history` is a list with the last 10 revisions, each with `at`, `result`, `by` and `note`.

#### Scenario: Inicialização na criação
- **WHEN** a new node is created
- **THEN** `level` = 0, `stableSequence` = 0, `revisions` = 0, `status` = `active`, and `nextReview` = `createdAt` + level-0 interval

### Requirement: Revalidação com resultado
The system SHALL allow revalidating a node or an edge, given the result and an optional note. Every revalidation MUST increment `revisions`, set `validatedAt` to the current instant, recompute the `hash` of local sources and append an entry to `history`. The result can be:
- `unchanged`: the content is still correct. `stableSequence` is incremented. If it reaches `reviewsToPromote` and the level is not the max, `level` goes up 1 and `stableSequence` resets to 0.
- `changed`: the content was fixed. `level` drops by 2 (minimum 0) and `stableSequence` resets to 0.
- `invalid`: the knowledge no longer holds. `status` becomes `deprecated`, the item is preserved for history and its connected edges also become `deprecated`.

Except for `invalid`, `status` returns to `active`, and `nextReview` becomes `validatedAt` + the resulting level's interval.

#### Scenario: Promoção após revisões estáveis
- **WHEN** a level-1 node with `stableSequence` = 1 is revalidated as `unchanged`, with `reviewsToPromote` = 2
- **THEN** the node moves to level 2, `stableSequence` = 0, and the next review is 30 days later

#### Scenario: Rebaixamento por alteração
- **WHEN** a level-4 node is revalidated as `changed`
- **THEN** the node moves to level 2, and the next review is 30 days later

#### Scenario: Teto de consolidação
- **WHEN** a level-5 node is revalidated as `unchanged` several times
- **THEN** it stays at level 5, with reviews every 240 days

#### Scenario: Invalidação propaga para arestas
- **WHEN** the `endpoint:post-wallet-withdraw` node is revalidated as `invalid`
- **THEN** it and all edges with it as source or target get status `deprecated`

### Requirement: Expiração por prazo
The system SHALL consider expired every `active` item whose `nextReview` is before the current instant. Reads (search, neighborhood, detail) MUST flag those items as expired without hiding the content. The maintenance command MUST persist the `expired` status on those items.

#### Scenario: Leitura de item vencido
- **WHEN** an agent queries a node whose `nextReview` has passed
- **THEN** the result shows the content with `expired: true` and the recommendation to revalidate before trusting it

### Requirement: Detecção de mudança nas fontes
The system SHALL offer a verification that recomputes the hash of all local sources and compares it with the stored hash. An item with any changed or removed source MUST move to status `suspect`, with `nextReview` equal to the current instant. The consolidation level and stable sequence are preserved until revalidation.

#### Scenario: Arquivo de código alterado
- **WHEN** `internal/withdraw/service.go` from `enginex-wallet` changes after the registration of the node citing it
- **THEN** verification marks the node as `suspect` and lists the divergent source

#### Scenario: Repo não clonado
- **WHEN** the source points to a repo under `enginex-projects/` missing on the machine
- **THEN** verification does not change the item status and reports the source as "unavailable"
