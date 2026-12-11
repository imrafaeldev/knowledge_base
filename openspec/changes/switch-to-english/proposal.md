## Why

The KG tool is written entirely in Portuguese (CLI commands, code identifiers, schema/data keys, viewer UI, docs), which blocks contributions and reuse outside pt-BR contexts. Switching to English-only makes commands, code, and documentation accessible to the standard English-speaking tooling and contributor base.

## What Changes

- **BREAKING** Rename all CLI commands and flags to English (e.g. `buscar` → `search`, `mostrar` → `show`, `adicionar-no` → `add-node`, `verificar-fontes` → `verify-sources`, `servir` → `serve`, `semear` → `seed`, `saude` → `health`, `manutencao` → `maintenance`, `ligar` → `link`, `revalidar` → `revalidate`, `doutor` → `doctor`; `canvas` subactions `criar/mostrar/listar/buscar/remover/validar/verificar` → `create/show/list/search/remove/validate/verify`).
- **BREAKING** Rename all code identifiers to English: modules (`semear.py`, `busca.py`, `fontes.py`, `modelo.py`, `ciclo.py`, `armazenamento.py`, `servidor.py`, `servico.py`, `instalacao.py`, `segredos.py`), functions (`adicionar_no`, `atualizar_no`, `verificar_fontes`, `carregar`, etc.), and error type `ErroKG` → `KGError`.
- **BREAKING** Rename schema and data keys to English (`titulo` → `title`, `resumo` → `summary`, `descricao` → `description`, `dominio` → `domain`, `fontes` → `sources`, `ciclo` → `lifecycle`, `proximaRevisao` → `nextReview`, status `vencido/suspeito/obsoleto` → `expired/suspect/deprecated`, results `inalterado/alterado/invalido` → `unchanged/changed/invalid`, etc.) and migrate `data/<project>/graph.json`, `data/<project>/schema.json`, and `knowledge/schema.json` seed.
- **BREAKING** Rewrite all user-facing strings to English: CLI help, output messages, error messages (`erro:` → `error:`), JSON field names, MCP tool names, and the static viewer (`knowledge/viewer/*.js`, `*.html`, `*.css`) UI labels.
- **BREAKING** Rewrite documentation to English: `README.md`, `AGENTS.md`/`CLAUDE.md` protocol text, CLI `--help`, and `openspec/config.yaml` project context (`Idioma: português` → English). Commit messages switch to English going forward (no retroactive rewrite).
- Remove Portuguese aliases: old PT commands, flags (`--de-json`, `--dominio`, `--descricao`, `--proximidade-min`, etc.), and PT module import paths stop working. No deprecation shim.
- Update test suite (`tests/test_kg*.py`, fixtures, viewer tests) to the English surface and migrate existing specs' PT command examples.

## Capabilities

### New Capabilities

- `english-only`: English-only contract for the whole application — CLI surface, code identifiers, schema/data keys, viewer UI, MCP tools, error/output strings, and docs. This is the umbrella capability for the rename; per-area requirement deltas live in the modified capabilities below.

### Modified Capabilities

- `grafo-conhecimento/protocolo-agentes`: CLI examples and protocol language change from pt-BR to English; command names in `AGENTS.md` and agent instructions change.
- `grafo-conhecimento/modelo`: node/edge/schema field names and validation messages change from PT keys to EN keys.
- `grafo-conhecimento/ciclo-de-vida`: lifecycle `status` and revalidation `resultado` enum values change from PT to EN.
- `grafo-conhecimento/visualizador`: `serve` command name plus viewer UI strings and served JSON keys change from PT to EN.

## Impact

- Affected code: `scripts/kg.py`, all `scripts/kglib/*.py`, `knowledge/viewer/*`, `knowledge/schema.json`, `data/enginex/*`, `tests/*`, `README.md`, `AGENTS.md`, `openspec/config.yaml` context line.
- **BREAKING** for every consumer: shell history, scripts, agent skills, MCP clients, and bookmarks using PT commands/keys break and must be updated.
- Data migration is one-way; backups of `data/<project>/` should be taken before migration. No runtime dependency changes (still Python 3 stdlib only).
