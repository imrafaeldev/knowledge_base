## Context

A CLI concentra a lógica em `cmd_*` de `kg.py`, que leem argumentos do argparse e imprimem. O OpenCanvas usa o SDK MCP em Node; o kg é Python stdlib, e o protocolo MCP por stdio é simples o bastante (JSON-RPC 2.0, uma mensagem por linha).

## Goals / Non-Goals

**Goals:**
- Uma única implementação de cada operação, chamada pela CLI e pelo MCP.
- Instalação que não destrói configuração do usuário.

**Non-Goals:**
- Transporte HTTP/SSE, `resources` e `prompts` do MCP.
- Publicar pacote; o registro aponta para este checkout.

## Decisions

1. **Camada de serviço `kglib/servico.py`**: funções `buscar(args: dict)`, `adicionar_no(...)`, `canvas_criar(...)` etc. recebem dicionários e devolvem os dados que a CLI imprime em `--json`. Os `cmd_*` passam a montar o dicionário a partir do argparse e formatar o texto. Isso preserva as saídas atuais (os testes existentes verificam). Alternativa: o MCP chamar `kg.py` por subprocess. Rejeitada por custo e por depender de parsing de texto.

2. **Protocolo**: `protocolVersion` devolvido é o pedido pelo cliente quando conhecido (`2025-06-18`, `2025-03-26`, `2024-11-05`), senão `2025-06-18`. `tools/call` devolve `{content:[{type:"text", text: json}], isError}` e, para resultados objeto, também `structuredContent`.

3. **Esquemas de entrada** declarados à mão por ferramenta (JSON Schema simples), espelhando os argumentos da CLI. `canvas_criar` recebe `documento` (objeto), não um caminho.

4. **Seleção de projeto**: igual à CLI (`KG_PROJETO`, nome da raiz das fontes ou cwd). O host inicia o servidor no diretório do projeto, então o comportamento coincide com o da CLI no mesmo diretório.

5. **`canvas_abrir`**: sonda `GET /canvas/indice.json` em `127.0.0.1:<porta>`; se a resposta não for do kg, falha; se não houver resposta, inicia `kg.py servir --host 127.0.0.1 --porta <p>` com `start_new_session=True`, stdout/stderr descartados, e espera até 5 s.

6. **Formatos dos hosts**: Claude Code `~/.claude.json` → `mcpServers.kg = {type:"stdio", command, args, env}` (ou `<dir>/.mcp.json`); Cursor `~/.cursor/mcp.json` → `mcpServers.kg`; Codex `~/.codex/config.toml` → bloco `[mcp_servers.kg]` + `[mcp_servers.kg.env]` gerenciado entre marcadores de comentário; OpenCode `~/.config/opencode/opencode.json` → `mcp.kg = {type:"local", command:[...], enabled:true, environment}`. A entrada gerenciada é reconhecida por `env.KG_GERENCIADO = "1"`.

7. **Skill** copiada para `~/.claude/skills/kg`, `~/.codex/skills/kg` e `~/.cursor/skills/kg` com um arquivo `.kg-gerenciado` contendo o hash do conteúdo, usado pelo doutor e pela desinstalação.

## Risks / Trade-offs

- [Editar `~/.claude.json` enquanto o Claude Code roda] → escrita atômica, backup e recomendação de `--projeto` na documentação.
- [Formato de config dos hosts mudar] → o doutor reporta a inconsistência; os testes cobrem o formato atual.
