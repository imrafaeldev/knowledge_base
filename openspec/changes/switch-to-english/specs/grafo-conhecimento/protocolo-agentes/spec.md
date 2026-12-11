## MODIFIED Requirements

### Requirement: AGENTS.md canônico na raiz
The workspace MUST have an `AGENTS.md` at the root with the graph protocol. The protocol covers: when to query, how to query (with command examples), when and how to revalidate, what to record, what to never record, and the quality criteria for nodes and edges. The document MUST be written in English, with copy-ready commands using the English CLI (`search`, `show`, `neighbors`, `add-node`, `link`, `revalidate`, `pending`, `health`).

#### Scenario: Agente novo no workspace
- **WHEN** a Codex or OpenCode agent starts a session in `/home/rafael/enginex`
- **THEN** the automatically loaded `AGENTS.md` contains the complete graph protocol in English with English command examples

### Requirement: Revalidação oportunista
The protocol MUST instruct the agent to revalidate every `expired` or `suspect` item it relies on during the task, checking the sources and recording the result (`unchanged`, `changed` or `invalid`) with a short note. When starting work in a repo, the agent MUST check that repo's pending queue and revalidate up to 3 items when the cost is low.

#### Scenario: Agente usa nó vencido
- **WHEN** a search returns a node with `expired: true`, and the agent uses that information
- **THEN** the protocol requires checking the source and recording the revalidation before finishing the task
