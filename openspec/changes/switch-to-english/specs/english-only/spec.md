## Purpose

Defines the English-only contract for the entire KG application: CLI surface, code identifiers, data and schema keys, viewer UI, agent protocol, and documentation are all in English, with no Portuguese aliases.

## ADDED Requirements

### Requirement: English CLI surface

The system SHALL expose all commands and flags in English. The command set MUST be: `search`, `show`, `neighbors`, `add-node`, `update-node`, `link`, `revalidate`, `pending`, `verify-sources`, `maintenance`, `health`, `validate`, `seed`, `serve`, `mcp`, `install`, `uninstall`, `doctor`, plus `canvas create|update|show|list|search|remove|validate|deep|verify`. Flags MUST be English (`--domain`, `--description`, `--proximity-min`, `--from-json`, `--details`, `--details-file`, `--remove-source`, `--remove-tag`, `--no-domain`, `--include-deprecated`, `--window-days`, `--limit`, `--relation`, `--port`, `--host`, `--force`, `--data`, `--project`, `--targets`, `--dry-run`, `--review`, `--revision`, `--by`, `--note`). Portuguese command or flag names MUST NOT be accepted.

#### Scenario: Old Portuguese command rejected
- **WHEN** a user runs `kg.py buscar saque` or `kg.py servir`
- **THEN** the parser exits with an error listing the English equivalents `search` and `serve`

#### Scenario: English help is coherent
- **WHEN** a user runs `kg.py --help` or `kg.py search --help`
- **THEN** every command, flag, and description is shown in English with no Portuguese text

### Requirement: English code identifiers

All Python modules, functions, classes, and exception types SHALL use English names (`search.py`, `sources.py`, `model.py`, `lifecycle.py`, `storage.py`, `server.py`, `service.py`, `setup.py`, `secrets.py`, `seed.py`, `KGError`, `add_node`, `update_node`, `verify_sources`, etc.). Portuguese module paths (e.g. `kglib.semear`, `kglib.busca`, `ErroKG`) MUST NOT remain importable.

#### Scenario: English imports work
- **WHEN** an agent or test imports `kglib.seed`, `kglib.search`, or `KGError`
- **THEN** the import succeeds and the old `kglib.semear` / `ErroKG` import fails with `ModuleNotFoundError` / `ImportError`

### Requirement: English schema and data keys

Graph files (`data/<project>/graph.json`), project schemas (`data/<project>/schema.json`), and the seed (`knowledge/schema.json`) SHALL use English keys: `title`, `summary`, `details`, `domain`, `sources`, `description`, `proximity`, `lifecycle` (`createdAt`, `validatedAt`, `nextReview`, `level`, `stableSequence`, `revisions`, `status`, `history` with `at`/`result`/`by`/`note`), status `active|expired|suspect|deprecated`, revalidation results `unchanged|changed|invalid`. The system MUST migrate existing PT-keyed data one-way at implementation time and MUST reject unknown PT keys afterwards.

#### Scenario: Migrated graph loads
- **WHEN** the migrated `data/enginex/graph.json` with `title`/`lifecycle`/`nextReview` is loaded and validated
- **THEN** validation passes and every node exposes `status` in `active|expired|suspect|deprecated`

#### Scenario: Portuguese keys rejected
- **WHEN** a write contains `titulo`, `ciclo`, or `proximaRevisao`
- **THEN** the operation fails with an English error naming the valid English key

### Requirement: English user-facing strings and viewer

All CLI help, stdout messages, stderr errors (`error:` prefix), JSON output keys, MCP tool names, and the static viewer UI (`knowledge/viewer/*`) SHALL be in English. Viewer labels, filters, detail panel, command palette, and copied CLI snippets MUST reference English commands and keys.

#### Scenario: Viewer is English-only
- **WHEN** a user opens the viewer, searches, filters by status, and opens the detail panel
- **THEN** every label, status badge (`active`, `expired`, `suspect`, `deprecated`), and suggested command (e.g. `kg.py revalidate <id> --result unchanged`) is in English

### Requirement: English documentation and no Portuguese fallback

`README.md`, `AGENTS.md`/`CLAUDE.md`, CLI `--help`, error messages, and `openspec/config.yaml` project context SHALL be written in English. Old Portuguese commands, flags, keys, and import paths SHALL have no alias or shim; migration is manual from backups. New commit messages SHALL be in English (history is not rewritten).

#### Scenario: Docs reference English commands
- **WHEN** an agent reads `AGENTS.md` for the revalidation workflow
- **THEN** it finds only English commands such as `kg.py search`, `kg.py show <id>`, and `kg.py revalidate <id> --result unchanged`
