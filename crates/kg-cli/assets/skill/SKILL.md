---
name: kg
description: Workspace knowledge graph and canvases. Use before exploring code (check what is already known), when finishing a task (record what you learned) and whenever you explain something visually (architecture, flow, investigation, decision): the kg keeps the explanation as a canvas linked to the graph nodes.
---

# kg: knowledge of everything the AI does

The kg has two layers, both stored in the kg database:

- **Graph**: atomic, verifiable facts (nodes) and why they relate (described edges), with hashed sources and a review cycle that expires.
- **Canvases**: visual explanations written as a semantic JSON DSL, linked to the nodes they explain, with optimistic revisions between agents and staleness detection.

Tools come from the MCP server (`kg_*` and `canvas_*`) or the `kg` CLI. The project comes from `$KG_PROJECT`, from the registered root that contains the current directory, or from the directory name. There are several projects: `kg_projects` lists them and every tool accepts `project` to read or write another one. Record each fact in the project it belongs to.

## Workflow

1. **Before exploring:** `kg_context` with `query` (the task in a few words) and `files` (the ones you will touch). One call returns nodes, relations, `attention`, `gaps` and `omitted`, within `budget` tokens. On hosts without the file hook, call `kg_about_file` before opening or editing cited files (CLI: `kg about <path>`). **Confirm at the source** everything listed in `attention` (suspect or expired) before relying on it, and revalidate (`kg_revalidate`) what you use. `gaps` shows what the kg does not know: record what you learn. Go deeper only when needed: `kg_show`, `kg_neighbors`, `kg_search`, `canvas_get`.
2. **When explaining something:** look for an existing canvas (`canvas_list` shows the nodes each one cites, or `canvas_search`). Update it if it exists (`canvas_update` with the current `revision`); otherwise create one (`canvas_create`). Hand over the URL from `canvas_open`. Fix validation errors by their `code`, `path` and `hint`.
3. **When finishing:** record non-trivial knowledge **in one atomic batch** (`kg_record`): every `create_node` (always with a source) and `link` (describing *why* and *how*) at once. A new node can be linked before it exists with a `ref` (`"$limit"`). The batch validates everything before writing: on failure nothing is written and the answer lists **all** errors with their path; fix and resend. `simulate: true` checks without writing.

```json
{"operations": [
  {"op": "create_node", "ref": "$limit", "type": "business-rule", "title": "Daily withdrawal limit",
   "summary": "Withdrawals have a daily per-user limit.", "sources": ["conversation:limit"]},
  {"op": "link", "from": "service:wallet", "type": "applies-rule", "to": "$limit",
   "description": "The service caps daily withdrawals."}
]}
```

4. **When closing a task:** dossier, synthesis, close (`kg_task_dossier`, `kg_task_report`, `kg_task_close`): the investigation scaffolding becomes a few durable nodes. If the session changed code and **nothing of value was learned**, declare it with `kg_nothing_to_record` and the reason; the stop reminder gives the `host` and `session` to repeat in the declaration.

## Specs and Changes (what the product must do)

The graph keeps observed facts; current requirements and proposals live in `kg_spec_*` and `kg_change_*`. Read the specs before changing behavior, never rewrite a spec to match the code, and never approve in the user's place. Contract, lifecycle, conflicts, evidence and orchestration are in [`changes.md`](changes.md); the flows `kg:explore`, `kg:propose`, `kg:apply`, `kg:verify`, `kg:archive` and `kg:config` are in `fluxos/`, and the roles of the delegated agents in `papeis/`. On hosts that support MCP prompts the ready-made starts are `/kg-comecar`, `/kg-registrar`, `/kg-explicar` and `/kg-revisar-canvas` (texts in `prompts/`).

## Duplicates: update instead of recreating

Search before creating a node (`kg_search`). If the fact is already there, update the existing node (`kg_update_node`, adding sources and aliases) instead of creating another. Same fact recorded twice? `kg_merge` keeps one and absorbs the other.

## Suspicion

When a fact changes, what depends on it becomes `suspect` (`dependency: <id>`). Check the dependency and the item at the source before relying on it, then revalidate (`changed` warns its dependents; `unchanged` if it still holds).

## Secrets

Nothing that looks like a credential is written without explicit confirmation. On a secret error, ask the user (without repeating the value) and, only with a clear yes, repeat the call with `secretConfirmed`.

## Canvas: when and how

Create a canvas when the answer gains from visual structure: a system's composition, message order, cause and effect, states, a conditional decision, before/after, comparison, evolution, code that backs a claim. For long questions ("from the concept to the edge cases") use a **deep collection** (`canvas_deep` tracks it).

Plan before the DSL: the reader's question and a one-sentence answer that already teaches; the decisive relation (part/whole, transformation, contrast, cause, condition, time, dependency) picks the visual pattern, not variety; measured values (comparison, trend, share, correlation, distribution) go in a `visual` chart with `unidade` and checked numbers; a concrete example from the sources or marked as illustration.

- Only the DSL of [`canvas.md`](canvas.md). Never HTML, CSS, JS, free SVG or coordinates: the layout belongs to the kg.
- `nos` links the canvas to the graph nodes it explains; `fontes` uses the same notation as node sources.
- `procedencia` (`verificado`, `inferido`, `hipotetico`) only as the evidence allows. Absence is not verification.
- **Do not type what the kg already knows:** `canvas_generate` returns valid blocks without writing (nodes table and slice, a node's relations, data tables and charts, a task timeline, a template of an existing canvas). Include them, adjust the text and write.
- Use the smallest set of blocks that answers the question; sections separate distinct questions. To orient newcomers to a domain keep one reading trail per domain (`trilha`, see `canvas.md`).

## Errors and revisions

- An error carries `code`, `path` and `hint`: fix only that point, do not regenerate valid blocks. `canvas_validate` tests without writing; editorial warnings (`nivel: "editorial"`) do not block writing.
- `canvas_update` needs the current `revision`. On `CANVAS_REVISAO_CONFLITANTE` the error summarizes what changed since your revision and the authors in between: see the full diff with `canvas_diff` (`from` = yours, `to` = the current), reapply your change on top of the current version and send the new revision. Never erase another agent's work.
- The patch replaces whole top fields (`blocos`, `secoes`, `semantica`...); `null` removes an optional field.
- Outdated canvas (a source or node changed): check the divergences, adjust the content and update with `review: true`.

## Before handing a canvas over

- **Title swap:** if swapping the subject leaves the page the same, it lacks specific content.
- **No clicks, no color:** are the thesis and the relation visible and understandable from labels and text?
- **Fidelity:** does every relation, date and conclusion have a source or an inferred/hypothetical mark?
- **Validate with `strict: true`:** `canvas_validate` with `strict: true` turns editorial warnings into errors (verified without source, relative dates, a `semantica.termos` term missing from the text, a section without anchor, a metric without unit, a broken internal link). Fix each by `path` and `hint`. `[[preencher: ...]]` markers of a template are never saved: replace them all.
- **Reading:** if you can, open the canvas (`canvas_open`) on desktop and phone, in both themes.
