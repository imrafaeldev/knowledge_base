# Evidence and maintenance

- Verify the source, range, revision and dependency behind a claim. A matching hash confirms the recorded bytes or normalized block. Check meaning separately. `files` in context checks matched citations for this read. A gap can reflect quarantine or a missing match.
- Reading never earns a review. If a checked fact stands and a review is due or a divergence is resolved, use `kg_revalidate` with `unchanged` and a note identifying evidence. For a changed assertion edit the content once. Use `changed` when reviewing a changed dependency without a text edit. Use `invalid` only when the assertion is demonstrably obsolete.
- Investigate competing claims with `kg_show` and history. Compare scope, version and source authority. Record the disagreement and its evidence in the task. Keep unresolved claims out of conclusions. Restore or replace missing evidence before revalidation. Review the origin before dependents. Inspect `kg_pending` and `kg_health` after repair.
- One node should answer one independently revisable question. Split facts that expire separately. Preserve the original and its history until references are reconciled. Merge only equivalent claims with `kg_merge`. Mark similar but distinct facts with `distinctFrom` and a reason.
- Prefer the inferred domain when correct. Add overlapping tags for facets. `architecture/auth` selects architecture narrowed by auth. Check both scopes after moving a node.
- Point a consumer to its prerequisite with `depends-on`, a component to its whole with `part-of`, an implementation to its contract with `implements`. Describe the mechanism and cite evidence. Association alone does not imply causality. Use `isolatedAllowed` with a reason when no real edge exists.
- For changes across projects, compare explicit project reads by contract and version. Do not copy private payloads across boundaries. Never infer identity from repository names.
- Retry a conflict after rereading the affected facts. Inspect `kg_changes` for recent edits. Simulate an uncertain batch before committing. Only measured values belong in `kg_measure`.

Example MCP batch (substitute verified paths and identifiers)

```json
{"operations":[
  {"op":"create_node","ref":"$limit","type":"business-rule","title":"Daily withdrawal limit","summary":"Withdrawals have a daily per-user limit.","sources":[{"kind":"code","repo":"workspace","path":"src/withdraw.rs"}]},
  {"op":"link","from":"service:wallet","type":"applies-rule","to":"$limit","description":"The wallet checks the daily total before authorizing a withdrawal."}
]}
```

## Selective reads

- `kg_projects` with `linkedOnly: true` lists authorized peers of the session default. Request `kg_context` with `also: ["identity"]` and a shared group such as `contract-login`. Compare versions and preserve project-qualified IDs. Each project gets an equal budget. Do not include local files, task IDs, private query text, feedback or delta mode.
- Copy an `emergingGroups[].group` identifier from `kg_health` into `kg_context`. For example, `@depends-on/module:router` expands the anchor and its active direct dependents. Treat structural clusters as suggestions. Confirm the connection before assigning persistent tags.
- Use `adaptive: true` for ambiguous lexical ties. Recent `kg_useful` ratings by distinct authors can break ties. Feedback never proves correctness.
- For repeated single-project reads, set `delta: true` on both calls and send the previous `etag` as `ifNoneMatch`. On `unchanged`, reuse the retained answer. On `deltaFrom`, require the matching complete base. Rebuild **nodes, relations and attention** in returned order. Each integer indexes the same previous array from zero. Objects replace entries. Drop absent entries. Replace all other fields and discard `deltaFrom` and `patchTokens`. If unsure, request a full answer without a validator. Never append a patch.
- Inspect `kg_health.contradictions`. Check each opposing assertion's scope and evidence, then correct, distinguish the contexts or retire the invalid assertion. An explicit review alone cannot settle opposite claims. Check the original measurement carriers in `kg_measurements.conflicts` before correcting a measurement at its original key.
