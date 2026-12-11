## 1. Backup and data migration

- [ ] 1.1 Back up versioned data with `cp -r data data.bak.<date>` and verify the backup directory exists with `graph.json` and `schema.json` intact
- [ ] 1.2 Write throwaway `scripts/migrate_en.py` (stdlib only, key table from design.md) and verify it maps every PT key including nested `lifecycle.history` and `sources` on a fixture copy
- [ ] 1.3 Run the migration over `knowledge/schema.json`, `data/enginex/schema.json`, `data/enginex/graph.json`, delete the script, and verify `kg.py validate` passes on the migrated graph

## 2. Core Python layers (storage, model, lifecycle, service)

- [ ] 2.1 Rename `scripts/kglib/` modules to English (`storage`, `model`, `lifecycle`, `search`, `sources`, `service`, `server`, `setup`, `secrets`, `seed`) with `KGError`, and verify `python3 -c "from kglib.seed import seed; from kglib import KGError"` succeeds while old `kglib.semear` / `ErroKG` imports fail
- [ ] 2.2 Rename all functions/variables/keys inside those modules per the design table and verify `python3 -m unittest discover -s tests -p 'test_kg_modelo.py'` passes after updating only the imports it needs (full test update comes in section 5)
- [ ] 2.3 Translate user-visible strings in core layers (validation errors, `error:` prefix, status/result enums `active|expired|suspect|deprecated` and `unchanged|changed|invalid`) and verify `kg.py validate` and a failing write print English-only output

## 3. CLI surface (kg.py + canvas + MCP/setup)

- [ ] 3.1 Rename all `kg.py` commands, subcommands, and flags to the English set in design.md and verify `kg.py --help` lists only English commands and each PT command (e.g. `buscar`, `servir`) exits with an error suggesting the EN equivalent
- [ ] 3.2 Update canvas command handlers and MCP tool names plus `setup`/`uninstall`/`doctor` flows to English and verify `kg.py canvas --help` and `kg.py doctor` output English-only text

## 4. Viewer and server

- [ ] 4.1 Rename server route `/canvas/indice.json` to `/canvas/index.json` with EN JSON keys and verify `curl http://127.0.0.1:8765/canvas/index.json` returns `title`/`revision`/`updatedAt` keys while `/canvas/indice.json` returns 404
- [ ] 4.2 Translate all viewer UI strings, labels, filters, detail panel, and command palette (including copied `revalidate` snippets) in `knowledge/viewer/*` and verify a manual smoke test (open viewer, search, filter by `expired`, open detail panel) shows zero Portuguese text

## 5. Docs, config, tests, and specs

- [ ] 5.1 Rewrite `README.md`, `AGENTS.md`/`CLAUDE.md`, CLI help examples, and `openspec/config.yaml` context to English with a PT→EN command map, and verify `grep -ri "buscar\|servir\|semear\|titulo\|descricao" README.md AGENTS.md` returns no hits
- [ ] 5.2 Rename and translate `tests/test_kg*.py`, fixtures, and viewer tests to the English surface and verify `python3 -m unittest discover -s tests -p 'test_kg*.py'` is fully green
- [ ] 5.3 Update live `openspec/specs/` PT command/key examples affected by the rename and verify `openspec validate --strict` passes for the touched specs

## 6. Final gates

- [ ] 6.1 Run the residual-PT gate (`grep -r` for `titulo|descricao|ciclo|semear|servir|doutor|manutencao|verificar|mostrar|vizinhos|indice` outside archives/history) and verify it returns only accepted history hits
- [ ] 6.2 Run end-to-end smoke (`search`, `show`, `neighbors`, `pending`, `health`, `revalidate --result unchanged`, `serve --host 127.0.0.1`) and verify each command works in English and the viewer loads with migrated data
