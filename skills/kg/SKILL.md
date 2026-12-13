---
name: kg
description: Consult workspace knowledge before code exploration and record findings at task close. Use for graph evidence, Specs, Changes and canvas explanations.
---

# KG workflow

1. Confirm the project before writing. Explicit project or `KG_PROJECT` wins, followed by registered roots and authorized Git discovery. Use `kg_projects` if uncertain.
2. Reuse the supplied briefing or call `kg_context` with a short query and known files. Narrow by group or task. Reuse an etag via `ifNoneMatch` only with its retained answer. Check `truncated` before expanding with `kg_show`, `kg_neighbors` or `kg_search`.
3. Assess each fact and relation used. Verify consequential claims at the source. Without a file hook call `kg_about_file` before editing. Treat alerts, conflicts and inactive items as investigation only. See [evidence.md](evidence.md) for repair, groups, cross-project reads, adaptive ranking and deltas.
4. Read applicable Specs and Changes before changing behavior. Never approve for the user or rewrite requirements to match code. Load [changes.md](changes.md) and the relevant flow under `fluxos/` for contract work.
5. Search before creating. Update existing facts. Record durable findings with sources and meaningful links in one atomic `kg_record`. For tracked tasks use `kg_task_dossier`, `kg_task_report`, then `kg_task_close`. For code changes without durable learning, use `kg_nothing_to_record` with reason, host and session.

Never include credentials. A secret warning requires explicit confirmation without repeating the value.

For visual explanations reuse or create a linked canvas, validate strictly and return the `canvas_open` URL. Read [visual-review.md](visual-review.md) and [canvas.md](canvas.md) then.
