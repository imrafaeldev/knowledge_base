## 1. Núcleo

- [x] 1.1 Criar `scripts/kglib/hooks/nucleo.py` com o briefing (projeto, tarefas recentes, suspeitos/vencidos do repositório do cwd, lembrete; ≤ 15 linhas), o estado por `(host, sessao)` e a decisão de cobrança (editou, gravações desde o início, declaração, `cobrado`, continuado); testes em `tests/test_kg_hooks.py`
- [x] 1.2 Subcomando `kg hook inicio|editou|parada|compactar --host <h>`, com falha silenciosa, `KG_HOOKS=0` e `KG_DEBUG=1`; testes de entrada inválida e de tempo (< 300 ms em `editou`)

## 2. Adaptadores

- [x] 2.1 `hooks/claude.py`: normalização dos eventos `SessionStart`, `PostToolUse` e `Stop`, e saída (`additionalContext`, `decision: block`); testes com eventos de exemplo
- [x] 2.2 `hooks/codex.py`: `SessionStart` (todas as origens), `PostToolUse` de `apply_patch` e `Stop` (sempre JSON; `stop_hook_active`); testes com os payloads da documentação do Codex
- [x] 2.3 `hooks/opencode.py` (normalização do evento enviado pelo plugin) e `hooks/plugin_opencode.js` (Map de briefing, `experimental.chat.system.transform`, `experimental.session.compacting`, `tool.execute.after`, `session.idle`/`session.status`, sessões filhas ignoradas, `client.session.prompt` para a cobrança, degradação quando faltar gancho); teste em `tests/viewer/test_plugin_opencode.mjs` com `client` e `$` simulados

## 3. Declaração

- [x] 3.1 Implementar `kg_nada_a_registrar` (MCP) e `kg nada-a-registrar` (CLI) com host, sessão e motivo em `sessoes.jsonl` append-only; testes
- [x] 3.2 Incluir as declarações por agente em `kg saude`; teste

## 4. Instalação e diagnóstico

- [x] 4.1 Claude Code: registrar/remover `SessionStart`, `PostToolUse` (edição) e `Stop` em `settings.json` (usuário e `--projeto`, backup, gerenciado, `--simular`); testes em `tests/test_kg_instalar.py`
- [x] 4.2 Codex: mesclar/remover as entradas do kg em `$CODEX_HOME/hooks.json` ou `<projeto>/.codex/hooks.json`, preservando as de terceiros, com o aviso de aprovação em `/hooks`; teste com um `hooks.json` de fixture que já tem hooks de outra ferramenta
- [x] 4.3 opencode: gerar/remover `plugins/kg.js` (usuário e `--projeto`) com cabeçalho, caminhos absolutos do Python e do `kg.py`, sem tocar outros plugins; testes
- [x] 4.4 `kg doutor` por host: instalado, responde a evento de exemplo, aprovação do Codex, ganchos disponíveis na versão do `@opencode-ai/plugin`, Cursor só com skill, `KG_HOOKS=0`; testes

## 5. Verificação real

- [ ] 5.1 Claude Code: numa sessão real, conferir o briefing no início, a cobrança após editar sem registrar e a liberação após `kg_nada_a_registrar`
- [ ] 5.2 Codex: aprovar os hooks em `/hooks` e conferir briefing, continuação por `Stop` após `apply_patch` sem registro e liberação na segunda parada
- [ ] 5.3 opencode: conferir o briefing no prompt de sistema, a reaplicação após compactação e a mensagem de cobrança ao ficar ocioso

## 6. Documentação

- [x] 6.1 Documentar a integração por host (o que cada um faz, aprovação no Codex, `KG_HOOKS`, `kg_nada_a_registrar`) no README e na skill; rodar a suíte Python e a do visualizador
