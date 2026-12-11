# Knowledge Base

Grafo de conhecimento para agentes, com CLI e servidor MCP em Rust e interface
web em React.

## Executar localmente

Com Rust 1.88+ e Node.js 22+, execute a partir da raiz do repositório:

```sh
npm --prefix apps/web ci
npm --prefix apps/web run build
cargo run --locked -p kg-cli -- --database-url sqlite:knowledge-base.db \
  project create knowledge-base --root .
cargo run --locked -p kg-cli -- --database-url sqlite:knowledge-base.db serve
```

Abra <http://127.0.0.1:7420>. O banco SQLite é criado localmente. Use `kg mcp`
para servir pelo protocolo MCP via stdio e `kg --help` para ver os comandos.
