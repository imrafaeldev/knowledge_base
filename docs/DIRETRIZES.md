# Diretrizes do port do kg para Rust

Estas são as regras de trabalho do port, para qualquer pessoa ou agente que atue nele. O que falta fazer está em [INVENTARIO.md](INVENTARIO.md).

## Objetivo

Um kg **funcional** em Rust e React, com todos os recursos da versão em Python e do viewer em JS. A experiência é a mesma: mesmas ações, mesmas telas, mesmo fluxo. Muda só a stack.

- **Unidade de trabalho: a ação.** Cada ferramenta MCP, comando de CLI, rota HTTP e ação de tela da versão atual precisa existir no Rust ou no React. Não se trabalha arquivo a arquivo nem módulo a módulo.
- **Referência:** o Python (`scripts/kglib/`) e o viewer (`knowledge/viewer/`) em `/home/rafael/kg`. Eles dizem **o que** cada ação faz, não **como** ela deve ser escrita.
- **UI:** reescrita em React (`apps/web`), com a mesma aparência e os mesmos recursos do viewer. O viewer antigo não é reaproveitado.

## O que não fazer

- Comparar saída com o Python: nada de teste diferencial, saída byte a byte ou ranking idêntico.
- Portar os testes Python caso a caso.
- Criar documentos de acompanhamento além deste e do inventário.
- Deixar stubs, `todo!()` ou retornos fixos. Uma ação está pronta ou continua como `falta`.

## Verificação

- **Testes novos só quando o usuário pedir**, no fim da implementação.
- A verificação de cada entrega é compilar: `cargo check --workspace --all-targets` e, no web, `npm run build` em `apps/web`.
- Os gates completos (`cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`) só rodam quando o usuário pedir.
- Os testes existentes não são ampliados. Se uma mudança de comportamento quebrar algum, ajuste o mínimo.

## Convenções

- **Nomes:** identificadores em inglês (ferramentas, campos JSON, argumentos em camelCase, tipos). Nomes antigos em português podem ser aceitos como apelido na entrada.
- **Idioma do conteúdo:** todo texto que uma pessoa lê fica em português (canvas, Markdown, mensagens, dicas, rótulos, telas). As dicas citam os nomes do Rust, como `kg_add_node` e `secretConfirmed`.
- **Camadas:** a regra fica em `kg-core` (pura) ou `kg-engine` (`impl Kg`). MCP, CLI e HTTP são adaptadores finos sobre a mesma função do engine.
- **Escrita:** todo dado editável é gravado por `Store::commit` com revisão esperada (`ChangeSet`). `put_document` solto só serve para cache e importação. Os modelos a seguir são `Kg::changes_write` e `commit_canvases`.
- **Leitura não altera a revisão do projeto.**
- **Segurança HTTP:** CORS só para loopback e Tauri, com `Host` conferido e `KG_ALLOWED_HOSTS` para o túnel.

## Onde fica cada coisa

| Camada | Local |
|---|---|
| Regras puras | `crates/kg-core` |
| Persistência (SQLite, libsql, Postgres) | `crates/kg-store` |
| Importação e exportação do formato antigo | `crates/kg-legacy` |
| Casos de uso (`impl Kg`) | `crates/kg-engine` |
| MCP | `crates/kg-mcp/src/tools/<area>.rs`, mais uma linha em `tools/mod.rs` |
| CLI | `crates/kg-cli/src/commands/<area>.rs` |
| HTTP | `crates/kg-server/src/routes/<area>.rs` |
| UI | `apps/web` (React 19, Vite, PWA) |
| Desktop | `apps/desktop/src-tauri` |

## Execução

- A branch integrada é `rewrite/rust-port`, na worktree `~/kg-wt/rewrite-rust`. As entregas entram nela por commits locais pequenos, em português (`feat(area): ...`).
- **Um subagente por vez**, salvo quando o usuário pedir execução paralela.
- Build com pouco disco:
  ```
  export PATH=$HOME/.cargo/bin:$PATH CARGO_TARGET_DIR=$HOME/kg-wt/.targets/integ \
         CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=8
  ```
- Ao concluir uma ação, atualize o estado dela em `INVENTARIO.md`, no mesmo commit.

## Limites

- Sem push, deploy ou troca dos agentes para o binário Rust sem autorização do usuário.
- O Python não é removido.
- Nunca use o banco, os dados ou a configuração reais do usuário ao executar o Rust: use `KG_DATABASE_URL=sqlite:<tmp>`, `HOME` e `XDG_*` temporários e cópias de `data/`.
- `/home/rafael/kg` é a referência e tem alterações do usuário ainda não commitadas: só leitura.
