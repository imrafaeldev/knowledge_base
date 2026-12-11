## Context

`instalacao.py` registra MCP e skill por host (`claude`, `codex`, `cursor`, `opencode`), com backup e `KG_GERENCIADO`. Os três hosts com integração de sessão funcionam de formas diferentes (conferido nas versões instaladas: Codex 0.169.0, opencode 2.3.2 com `@opencode-ai/plugin` 1.17.11):

- **Claude Code:** hooks de comando em `settings.json`. Entrada JSON no stdin com `session_id`, `transcript_path`, `cwd`, `tool_name` e, no `Stop`, `stop_hook_active`. O `SessionStart` acrescenta contexto e o `Stop` pode bloquear com `decision: "block"`.
- **Codex:** hooks de comando em `hooks.json` (sistema, usuário em `$CODEX_HOME`, projeto em `.codex/` de camadas confiáveis) ou `[hooks]` no `config.toml`. Entrada com `session_id` (subagentes usam o do pai), `cwd`, `hook_event_name`, `turn_id`.
  - `SessionStart` tem `source` (`startup|resume|clear|compact|fork`) e aceita texto puro ou `hookSpecificOutput.additionalContext` como contexto de desenvolvedor; esse contexto é limitado a cerca de 2.500 tokens.
  - Edições chegam como `tool_name: "apply_patch"` (matchers `Edit|Write`).
  - `Stop` exige JSON. `{"decision":"block","reason":...}` cria um prompt de continuação; a entrada traz `stop_hook_active`.
  - Hooks novos ou alterados precisam ser aprovados em `/hooks` (o hash fica registrado).
  - O formato do transcript não é estável.
  - O usuário já tem um `~/.codex/hooks.json` com hooks de outra ferramenta.
- **opencode:** plugins JS/TS carregados de `plugins/`. O plugin recebe `{client, directory, worktree, $}` e devolve ganchos:
  - `event` (`session.created`, `session.idle`, `session.status`, `session.compacted`, `file.edited`...);
  - `tool.execute.after`;
  - `experimental.chat.system.transform` (`output.system: string[]`);
  - `experimental.session.compacting` (`output.context: string[]`).
  - Não há "Stop" que bloqueie. Uma nova mensagem pode ser enviada à sessão com `client.session.prompt`.

## Goals / Non-Goals

**Goals:** o mesmo comportamento observável nos três hosts; uma só implementação da lógica; nunca travar nem atrasar o agente; não tocar na configuração de terceiros.

**Non-Goals:** Cursor (continua com a skill; seus hooks podem entrar depois pelo mesmo núcleo); contornar a aprovação de hooks do Codex; avaliar a qualidade do que foi registrado.

## Decisions

1. **Núcleo em Python e adaptadores finos.** `kg hook <evento> --host <h>` lê o stdin e chama `hooks/<h>.normalizar(entrada) → {evento, sessao, cwd, origem, ferramenta, continuado, subagente}`. Em seguida executa `nucleo.<evento>(...)`, que decide (briefing em texto, cobrança sim/não, motivo), e devolve `hooks/<h>.formatar(evento, decisao)` para o stdout. Isso evita três implementações da regra de cobrança.
2. **Sinal de edição por hook pós-ferramenta** nos três hosts, em vez de ler o transcript (instável no Codex e diferente em cada host). `kg hook editou` só grava `editou: true` no estado da sessão e sai em poucos milissegundos.
3. **Estado por `(host, sessao)`** em `$XDG_RUNTIME_DIR` (ou no diretório temporário do sistema): `kg-hook-<host>-<sessao>.json`, com `inicio`, `editou` e `cobrado`. O `inicio` é gravado no evento de início; se faltar (hook instalado no meio da sessão), vale o instante do primeiro evento visto.
4. **"Gravou no kg"** é verificado no grafo, nos canvases e em `sessoes.jsonl`: itens com criação, validação ou entrada de histórico posterior a `inicio` e autor igual ao `KG_AGENTE` do host (`claude`, `codex`, `opencode`), ou uma declaração do mesmo host após `inicio`.
5. **Cobrança única com proteção dupla.** O campo `cobrado` do estado vale em todos os hosts; no Claude Code e no Codex, `stop_hook_active: true` também libera a parada. No Codex, a saída é sempre JSON: `{}` para seguir, `{"decision":"block","reason":...}` para cobrar.
6. **Subagentes fora da cobrança.** No Codex, `SubagentStop` não é instalado, e `Stop` só roda na sessão principal. No opencode, o plugin ignora sessões com `parentID` (consultado com `client.session.get`). No Claude Code, só `Stop` é instalado, não `SubagentStop`.
7. **Plugin do opencode gerado e fino.** O arquivo é JavaScript sem dependências, com o caminho do Python e do `kg.py` gravados na instalação (como o `opencanvas` faz no mesmo diretório). Cada gancho chama o núcleo pelo shell do Bun (`$`) com o evento em JSON no stdin e tempo limite de 3 s.
   - Briefing: calculado uma vez por sessão, guardado num `Map` e acrescentado em `experimental.chat.system.transform`. Recalculado após `session.compacted`.
   - Compactação: `experimental.session.compacting` acrescenta ao contexto de compactação a instrução de preservar os ids do kg citados e o que falta registrar.
   - Edição: `tool.execute.after` para `edit`, `write`, `patch` e `multiedit` chama `kg hook editou`.
   - Parada: em `session.idle` (ou `session.status` ocioso), se o núcleo decidir cobrar, o plugin chama `client.session.prompt` com o motivo como texto.
   - Qualquer erro é engolido e registrado só com `KG_DEBUG=1`.
8. **Mesclagem do `hooks.json` do Codex.** As entradas do kg são reconhecidas pelo comando (`... kg.py hook ... --host codex`) e marcadas com `statusMessage: "kg: ..."`. Na instalação, elas são substituídas se já existirem e acrescentadas se não; o resto do arquivo é preservado byte a byte nas chaves não tocadas, com escrita atômica e backup `*.bak-kg-*`. Prefere-se `hooks.json` a `config.toml` porque o kg já lida bem com JSON e o usuário já usa esse arquivo.
9. **Aprovação do Codex é do usuário.** O kg não tem como aprovar hooks e não usa nenhuma opção de contorno. `kg instalar` e `kg doutor` informam que é preciso aprovar em `/hooks` uma vez, e de novo quando o kg mudar o comando (por exemplo, após uma atualização que altere a entrada).
10. **Limites de contexto:** o briefing tem no máximo 15 linhas, abaixo do limite de contexto adicional do Codex, e o mesmo texto vale para os três hosts.

## Risks / Trade-offs

- [Ganchos `experimental.*` do opencode mudam ou somem] → o plugin testa a existência de cada recurso e degrada (sem briefing no sistema: envia o briefing como mensagem `noReply` em `session.created`). O `kg doutor` lê a versão de `@opencode-ai/plugin` e lista os ganchos ausentes.
- [`session.idle` está depreciado no opencode] → o plugin escuta também `session.status` com estado ocioso e deduplica por sessão.
- [A cobrança no opencode inicia um turno novo, que o usuário vê como mensagem] → o texto é identificado como vindo do kg e só acontece uma vez por sessão.
- [Hooks do Codex param de rodar depois de uma atualização do kg que muda o comando] → o comando instalado é estável (`<python> <kg.py> hook <evento> --host codex`). Mudanças de comportamento ficam no núcleo, não na entrada, para não exigir nova aprovação.
- [Projeto `.codex/hooks.json` só carrega em camadas confiáveis] → o `kg doutor` avisa quando `--projeto` foi usado num diretório não confiável pelo Codex, quando isso for detectável; senão, documenta a condição.

## Migration Plan

Instalação opcional por alvo. Para quem já tem o MCP instalado, `kg instalar` acrescenta a integração de sessão. `kg desinstalar --alvos <h>` reverte. Rollback de código: os hooks instalados chamam `kg hook`, que numa versão anterior não existe; por isso, ao reverter, rodar `kg desinstalar` antes.
