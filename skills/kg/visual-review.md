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
