## Context

See `proposal.md` (Why) and `specs/` (English-only contract plus deltas for `protocolo-agentes`, `modelo`, `ciclo-de-vida`, `visualizador`). Current state: PT identifiers everywhere — `scripts/kg.py` commands (`buscar`, `mostrar`, `adicionar-no`, `servir`, ...), `scripts/kglib/*.py` modules and functions, PT data/schema keys (`titulo`, `ciclo`, `proximaRevisao`, ...), PT viewer strings and route `/canvas/indice.json`, PT docs (`README.md`, `AGENTS.md`, `openspec/config.yaml` context). Constraint: Python 3 stdlib only, no build step for the viewer, tests via `python3 -m unittest discover -s tests -p 'test_kg*.py'`. User decisions: full scope, hard break (no PT aliases), migrate existing data.

## Goals / Non-Goals

**Goals:**
- Single big-bang rename to English across CLI, code, schema/data, viewer, MCP, docs, and specs examples.
- One-way data migration with backup, leaving no PT keys behind.
- Test suite green on the English surface.

**Non-Goals:**
- No PT→EN compatibility shim or deprecation period (explicitly rejected).
- No history rewrite (git log, old commit messages, archived OpenSpec changes stay in PT).
- No new features or behavior changes beyond the rename (e.g. no new filters, no ranking tweaks).
- No dependency additions; no entry-point rename (`scripts/kg.py` filename stays so invocations keep working).

## Decisions

- **Big-bang with a frozen mapping table, not incremental aliases.** Rationale: user chose hard break; a shim would double the CLI surface and test matrix. Alternative (temporary PT aliases with warnings) rejected per user answer. The mapping lives in `design.md`'s appendix during implementation and is deleted afterwards — single source while renaming.
  - Commands: `buscar→search`, `mostrar→show`, `vizinhos→neighbors`, `adicionar-no→add-node`, `atualizar-no→update-node`, `ligar→link`, `revalidar→revalidate`, `pendentes→pending`, `verificar-fontes→verify-sources`, `manutencao→maintenance`, `saude→health`, `validar→validate`, `semear→seed`, `servir→serve`, `doutor→doctor`, `instalar→install`, `desinstalar→uninstall`; canvas `criar→create`, `atualizar→update`, `mostrar→show`, `listar→list`, `buscar→search`, `remover→remove`, `validar→validate`, `verificar→verify` (`deep` stays).
  - Flags: `--de-json→--from-json`, `--dominio→--domain`, `--descricao→--description`, `--proximidade-min→--proximity-min`, `--detalhes→--details`, `--detalhes-arquivo→--details-file`, `--remover-fonte→--remove-source`, `--remover-tag→--remove-tag`, `--sem-dominio→--no-domain`, `--incluir-obsoletos→--include-deprecated`, `--janela-dias→--window-days`, `--relacao→--relation`, `--porta→--port`, `--forcar→--force`, `--dados→--data`, `--projeto→--project`, `--alvos→--targets`, `--simular→--dry-run`, `--revisar→--review`, `--revisao→--revision`, `--por→--by`, `--nota→--note`, `--limite→--limit`, `--tipo→--type`, `--tag→--tag` (already EN).
  - Modules: `semear→seed`, `busca→search`, `fontes→sources`, `modelo→model`, `ciclo→lifecycle`, `armazenamento→storage`, `servidor→server`, `servico→service`, `instalacao→setup`, `segredos→secrets`; `canvas*.py` keep filenames (already EN) but translate internals; `ErroKG→KGError`.
  - Data/schema keys: `nos→nodes`, `arestas→edges`, `versaoEsquema→schemaVersion`, `geradoEm→generatedAt`, `titulo→title`, `resumo→summary`, `detalhes→details`, `dominio→domain`, `fontes→sources`, `descricao→description`, `proximidade→proximity`, `proximidadePadrao→defaultProximity`, `resumoMaximo→maxSummary`, `tiposNo→nodeTypes`, `tiposRelacao→relationTypes`, `ciclo→lifecycle`, `criadoEm→createdAt`, `validadoEm→validatedAt`, `proximaRevisao→nextReview`, `nivel→level`, `sequenciaEstavel→stableSequence`, `revisoes→revisions`, `historico→history`, `em→at`, `resultado→result`, `por→by`, `nota→note`, `revisoesParaPromover→reviewsToPromote`, `origem→source`, `destino→target`; enums `ativo→active`, `vencido→expired`, `suspeito→suspect`, `obsoleto→deprecated`, `inalterado→unchanged`, `alterado→changed`, `invalido→invalid`; node types `servico→service`, `regra-negocio→business-rule`, etc.; relation types `depende-de→depends-on`, `aplica-regra→applies-rule`, etc.; canvas `revisao→revision`, `atualizadoEm→updatedAt`, `atualizadoPor→updatedBy`, `estado→state`, `blocos→blocks`, `secoes→sections`; route `/canvas/indice.json→/canvas/index.json`.
- **Data migration as a one-shot script, not hand edits.** Rationale: `graph.json` + `schema.json` are large and key renames must be atomic and repeatable. A throwaway `scripts/migrate_en.py` (stdlib only) loads each JSON, remaps keys recursively via the table above, writes deterministically (sorted keys, same formatting as storage layer), and is removed after the run. Alternative (manual find/replace) rejected — too error-prone on nested `history`/`sources`.
- **Order: seed → storage/model/lifecycle → service/CLI → MCP/setup → viewer+server → docs/config → tests/specs.** Rationale: inner layers define key names; CLI and viewer only consume them. Doing schema first lets validation catch stragglers. Viewer route rename (`indice→index`) ships in the same change since the server and JS are updated together — no mixed-version window to support.
- **Mechanical rename first, strings second, verified by grep.** Rationale: identifiers are grep-able (`titulo`, `descricao`, `ciclo`, `semear`, `ErroKG`, `indice`), UI copy is not. Pass 1: module/function/key renames + mapping script. Pass 2: help text, messages (`erro:`→`error:`), viewer labels, docs. Pass 3: `grep -r` for PT residuals (accented words, `titulo|descricao|ciclo|semear|servir|doutor|manutencao|verificar|mostrar|vizinhos|indice`) must return only history/archive hits.

## Risks / Trade-offs

- [Risk] Missed PT string in viewer JS or error path → Mitigation: residual-grep gate plus full test run and manual `serve` smoke test before finishing.
- [Risk] Data migration corrupts `data/enginex/graph.json` → Mitigation: `cp -r data data.bak.<date>` before migration; migration script refuses to run if backup missing; `validate` must pass post-migration.
- [Risk] Every external script/skill using PT commands breaks on upgrade → Mitigation: accepted by design (hard break); `README.md` gets a "PT → EN command map" section so users can sed their scripts.
- [Risk] Spec/example drift (old PT snippets in `openspec/specs/`, archived changes) → Mitigation: update live `openspec/specs/` examples and `AGENTS.md` in this change; archived changes intentionally left as history.
- [Risk] Rename fatigue — huge diff obscures logic changes → Mitigation: this change MUST contain zero logic changes; any behavior fix found mid-rename goes to a separate change.

## Migration Plan

1. Backup: `cp -r data data.bak.<date>` and confirm clean `git status`.
2. Run `scripts/migrate_en.py` over `knowledge/schema.json`, `data/enginex/schema.json`, `data/enginex/graph.json`; delete the script afterwards.
3. Rename code (modules → functions → CLI → MCP/setup → viewer/server → docs/config → tests/fixtures/specs examples) per Decisions order.
4. Gates: `python3 -m unittest discover -s tests -p 'test_kg*.py'` green; `kg.py validate` passes on migrated data; `kg.py --help` shows English only; viewer loads at `http://127.0.0.1:8765/` with English labels and `/canvas/index.json` serves; residual PT grep clean (excluding archives/history).
5. Rollback: restore `data.bak.<date>` + `git checkout -- .` before any commit; after merge, rollback is restore-from-backup (no shim to fall back to).
