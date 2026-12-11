## Why

Hoje os agentes falam com o kg só pela CLI, e cada host precisa aprender os comandos pelo protocolo em texto. O OpenCanvas expõe suas ferramentas por MCP a qualquer agente (Claude Code, Codex, Cursor, OpenCode), instala a integração com backup e diagnostica cada host. Para o kg virar o sistema de conhecimento de tudo que a IA faz, o grafo e os canvases precisam estar a uma chamada de ferramenta de qualquer agente, com o mesmo contrato e as mesmas validações.

## What Changes

- `kg mcp`: servidor MCP por stdio (JSON-RPC 2.0, Python stdlib) com ferramentas do grafo (`kg_buscar`, `kg_mostrar`, `kg_vizinhos`, `kg_pendentes`, `kg_saude`, `kg_adicionar_no`, `kg_atualizar_no`, `kg_ligar`, `kg_revalidar`) e dos canvases (`canvas_criar`, `canvas_obter`, `canvas_atualizar`, `canvas_listar`, `canvas_buscar`, `canvas_remover`, `canvas_validar`, `canvas_deep`, `canvas_abrir`). As ferramentas chamam as mesmas funções da CLI e devolvem os mesmos dados do `--json`; erros de validação voltam como resultado de erro com `codigo`, `caminho` e `dica`.
- Autoria: cada host é registrado com `KG_AGENTE` próprio, de modo que revisões e histórico mostram qual agente escreveu.
- `canvas_abrir` garante um servidor do visualizador só em `127.0.0.1` e devolve a URL do canvas, sem abrir o navegador.
- `kg instalar [--alvos claude,codex,cursor,opencode] [--projeto <dir>] [--simular]`: registra o servidor MCP em cada host (com backup do arquivo alterado, sem duplicar a entrada) e copia a skill `kg` para os hosts que têm skills. `kg desinstalar` remove só o que o kg gerencia. `kg doutor` diagnostica cada alvo.
- Skill `skills/kg/SKILL.md` e guia `skills/kg/canvas.md` (contrato da DSL, catálogo de padrões e guia de explicação, reescritos do OpenCanvas para o kg).

## Capabilities

### New Capabilities
- `conhecimento-canvas/integracao-agentes`: servidor MCP, ferramentas, autoria por agente, instalação, desinstalação e diagnóstico por host, e a skill distribuída.

### Modified Capabilities
<!-- nenhuma: a CLI continua igual; o MCP é outra porta para as mesmas funções -->

## Impact

- `scripts/kglib/mcp.py`, `scripts/kglib/instalacao.py`; subcomandos `mcp`, `instalar`, `desinstalar`, `doutor` em `kg.py`.
- Arquivos de configuração dos hosts, só quando o usuário roda `kg instalar`: `~/.claude.json` (ou `<dir>/.mcp.json` com `--projeto`), `~/.codex/config.toml`, `~/.cursor/mcp.json`, `~/.config/opencode/opencode.json`, e as skills em `~/.claude/skills/kg/`, `~/.codex/skills/kg/` e `~/.cursor/skills/kg/`.
- `skills/kg/`; testes `tests/test_kg_mcp.py` e `tests/test_kg_instalar.py` com `HOME` temporário.
