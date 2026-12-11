# Rust rewrite

The Rust implementation is a work in progress. It does not yet replace the original KG.

## View an imported graph

From the repository root, with Rust installed:

```sh
cargo run -p kg-cli -- --database-url sqlite:/path/to/kg.db import /path/to/data/project
cargo run -p kg-cli -- --database-url sqlite:/path/to/kg.db serve
```

Open `http://127.0.0.1:7420/snapshot/project/index.html`. `project` is the imported
directory name, or the value of `--project` supplied to `import`. To run the server
outside the repository root, set `KG_SNAPSHOT_VIEWER_DIR` to the absolute path to
`knowledge/viewer`.

This compatibility view serves the original viewer and the exact graph and schema
saved at import time. It is read-only and **does not show subsequent database edits**.
The experimental `/live/project/index.html` view projects current database nodes,
edges, tasks and schema into the original viewer. Its canvas index, search corpus
and journal are derived from database records. Canvas revision snapshots are imported
from `canvas/.revisoes` and can be listed, retrieved and compared. Domain metadata
such as legacy `repos` is preserved in the database for new imports. Earlier imports
may lack this metadata and the canvas revision snapshots; their original files are
not modified. This view is not yet guaranteed to preserve every original field or feature.
Compatibility URLs use the original Portuguese type prefixes, including for nodes
and edges created after import. If two database IDs project to the same original ID,
the live graph reports a conflict instead of silently merging them.

Neither view is the React PWA or the Tauri application. The journal compatibility
endpoint supports date ranges, relative durations and the original filters. Other
original server features and legacy binary import are incomplete. Do not use this
view as evidence of complete migration.

## Semantic node search

Search remains lexical by default. `--mode hybrid` fuses lexical and semantic ranks;
`--mode auto` does so only when lexical matches are incomplete. Semantic modes return
`results` and `warnings`; the default lexical output remains a list.

Embeddings are optional. `KG_EMBEDDINGS_CMD` receives `{"modelo": "...", "textos":
[...]}` on stdin and must return `{"vetores": [[...], ...]}`. Alternatively,
`KG_EMBEDDINGS_URL` uses the OpenAI-style `/v1/embeddings` request/response format.
Loopback endpoints are allowed; external hosts are refused unless
`KG_EMBEDDINGS_REMOTO=1`. Requests time out after five seconds. Vectors are cached
outside the repository under `$XDG_CACHE_HOME/kg/<project>/.semantica/` (or
`~/.cache/kg/<project>/.semantica/`).

```sh
cargo run -p kg-cli -- search project "how to reverse a withdrawal" --mode auto
cargo run -p kg-cli -- semantics project status
cargo run -p kg-cli -- semantics project warm
```

## Export a project

Export the current database state back to the legacy JSON layout. The destination
must not already exist; export never replaces existing files.

```sh
cargo run -p kg-cli -- --database-url sqlite:/path/to/kg.db export project /path/to/export/project
```

Run the Rust checks with `cargo test --locked`.
