## Context

`fontes.verificar` calcula o estado de uma fonte; `instalacao.py` já edita configurações JSON/TOML dos hosts com backup e marcação de gerenciado (`KG_GERENCIADO`). O Claude Code executa hooks configurados em `settings.json` e entrega um JSON no stdin com `session_id`, `tool_name` e `tool_input`.

## Goals / Non-Goals

**Goals:** contexto no momento certo, sem custo quando não há nada a dizer; nunca atrapalhar a ferramenta do agente.

**Non-Goals:** hooks para Codex/Cursor/opencode nesta mudança; indexar símbolos (funções) do código.

## Decisions

1. **Índice calculado na hora**, sem arquivo persistido: varrer ~600 itens e ~30 canvases custa milissegundos; persistir exigiria invalidação.
2. **Evento do hook:** `PostToolUse` para `Read` (o contexto chega junto com o conteúdo lido) e `PreToolUse` para `Edit`/`Write` (antes da mudança). O formato de saída (`hookSpecificOutput.additionalContext`) será conferido na documentação do Claude Code durante a implementação; o comando isola esse formato numa função para ajustes.
3. **Deduplicação por sessão** em `$XDG_RUNTIME_DIR` (ou diretório temporário do sistema) `kg-hook-<session_id>.json`, nunca no repositório.
4. **Falha silenciosa**: qualquer exceção resulta em saída vazia e código 0; diagnósticos vão para o stderr só com `KG_DEBUG=1`.
5. **Estado da fonte só para as que casaram**, limitado a 20 fontes por consulta, para manter o tempo baixo.

## Risks / Trade-offs

- [Ruído de contexto em sessões longas] → limite de 12 linhas, deduplicação e silêncio quando não há conhecimento.
- [Mudança no contrato de hooks do host] → `kg doutor` testa o comando com um evento de exemplo e avisa se a saída não for aceita.
