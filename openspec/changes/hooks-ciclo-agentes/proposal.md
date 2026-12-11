## Why

O protocolo do kg (consultar antes, registrar ao final) existe só como texto na skill e nas instruções do MCP. Ele depende de o agente lembrar, e os números mostram que muitas vezes não lembra: nós sem apelidos, sem autor, relações genéricas e, principalmente, sessões que mexem em código sem deixar nada no grafo. Um sistema operado 100% por agentes precisa que o ambiente garanta o ciclo, não a memória do agente. Os três hosts usados com o kg têm mecanismos para isso: hooks no Claude Code e no Codex e plugins com eventos no opencode. Hoje as escritas no enginex vêm sobretudo do opencode e do Claude. Cobrir só um host deixaria a maior parte do trabalho sem garantia.

## What Changes

- **Núcleo único, adaptadores por host:** a lógica (briefing, registro de edição, cobrança na parada) fica num só lugar, em `kg hook <evento> --host <claude|codex|opencode>`, que recebe o evento do host, normaliza e devolve a saída no formato que o host espera.
- **Início de sessão (e depois de compactar o contexto):** injeta um briefing curto com o projeto ativo, as tarefas recentes, os itens suspeitos ou vencidos ligados ao repositório do diretório atual e o lembrete do fluxo.
  - Claude Code e Codex: hook `SessionStart` (inclusive `compact` e `resume`).
  - opencode: o plugin acrescenta o briefing ao prompt de sistema da sessão e o recalcula após `session.compacted`. Antes da compactação, também pede que o resumo preserve os ids do kg usados.
- **Registro de edição:** um hook pós-ferramenta marca que a sessão alterou arquivos.
  - Claude Code: `Edit`, `Write`, `MultiEdit` e `NotebookEdit`.
  - Codex: `apply_patch` (matchers `Edit|Write`).
  - opencode: `tool.execute.after` das ferramentas de edição.
  - Esse sinal substitui a leitura do transcript, cujo formato o Codex declara instável.
- **Cobrança na parada:** se a sessão alterou arquivos e não gravou nada no kg nem declarou "nada a registrar", o agente recebe, uma única vez por sessão, a instrução de registrar ou declarar.
  - Claude Code e Codex: hook `Stop` com `decision: "block"`. No Codex, isso gera um prompt de continuação.
  - opencode: ao ficar ocioso (`session.idle`/`session.status`), o plugin envia essa instrução como nova mensagem da sessão.
  - Subagentes e sessões filhas não são cobrados.
- **Escape explícito:** `kg_nada_a_registrar` registra, sem criar nós, que a sessão terminou sem conhecimento novo, com o motivo.
- **Instalação por host em `kg instalar`:**
  - Claude Code: `settings.json`.
  - Codex: `hooks.json` do usuário ou do projeto, mesclado com os hooks que já existem ali, sem tocá-los. O comando avisa que hooks novos precisam ser aprovados uma vez em `/hooks`.
  - opencode: um arquivo de plugin gerado (`plugins/kg.js`), fino, que só chama o núcleo.
  - `kg desinstalar` remove só o que o kg instalou. `kg doutor` mostra, por host, se os hooks estão presentes e se respondem, se o Codex ainda espera aprovação e se a versão da API de plugins do opencode tem os ganchos usados.
- `KG_HOOKS=0` desliga tudo. O Cursor continua só com a skill.

## Capabilities

### New Capabilities

(nenhuma)

### Modified Capabilities

- `grafo-conhecimento/protocolo-agentes`: o ciclo consultar/registrar passa a ser reforçado pelo ambiente nos três hosts, com briefing no início, registro de edição e cobrança na parada.
- `conhecimento-canvas/integracao-agentes`: instalação reversível e diagnóstico dos hooks e do plugin por host, e a ferramenta `kg_nada_a_registrar`.

## Impact

- Novo `scripts/kglib/hooks/`:
  - `nucleo.py`: briefing, estado por sessão, decisão de cobrança;
  - `claude.py`, `codex.py` e `opencode.py`: normalização da entrada e formatação da saída de cada host;
  - `plugin_opencode.js`: modelo do plugin.
- `scripts/kg.py`: subcomando `kg hook inicio|editou|parada|compactar --host`. `scripts/kglib/mcp.py`: `kg_nada_a_registrar`.
- `scripts/kglib/instalacao.py`:
  - Claude Code: `~/.claude/settings.json` (ou `<projeto>/.claude/settings.json`);
  - Codex: `$CODEX_HOME/hooks.json` (ou `<projeto>/.codex/hooks.json`), mesclado preservando as entradas de terceiros;
  - opencode: `~/.config/opencode/plugins/kg.js` (ou `<projeto>/.opencode/plugins/kg.js`).
- Estado por sessão num diretório temporário do sistema, fora do repositório. As declarações de "nada a registrar" vão para `data/<projeto>/sessoes.jsonl` (append-only).
- Testes: novo `tests/test_kg_hooks.py` (eventos de exemplo dos três hosts), `tests/test_kg_instalar.py`, novo `tests/viewer/test_plugin_opencode.mjs` (plugin com cliente e shell simulados).
