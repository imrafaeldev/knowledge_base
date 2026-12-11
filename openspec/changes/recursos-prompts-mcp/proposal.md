## Why

O servidor MCP do kg só anuncia ferramentas (`capabilities: {tools}`). Isso obriga o agente a "chamar" o kg até para coisas que são conteúdo: um nó ou um canvas não pode ser anexado à conversa como contexto, referenciado por URI nem acompanhado quando muda. E o fluxo recomendado (começar consultando, registrar ao final, explicar com canvas) vive só na skill, que nem todo host carrega do mesmo jeito. O MCP tem duas primitivas feitas para isso, **resources** e **prompts**, e os hosts já as expõem ao usuário e ao agente (anexar com `@`, comandos com `/`).

## What Changes

- **Resources:** o servidor passa a anunciar `resources` com URIs estáveis:
  - `kg://<projeto>/no/<id>` e `kg://<projeto>/aresta/<id>` (Markdown legível: título, resumo, detalhes, status, fontes e relações);
  - `kg://<projeto>/canvas/<id>` e `kg://<projeto>/canvas/<id>/secao/<secao>` (DSL JSON do canvas ou da seção);
  - `kg://<projeto>/saude` (relatório de saúde).
  - `resources/list` pagina os canvases e os nós; `resources/templates/list` publica os modelos de URI.
- **Assinaturas:** `resources/subscribe` faz o servidor avisar (`notifications/resources/updated`) quando o nó ou canvas assinado muda, inclusive por outro agente; `listChanged` avisa quando surgem ou somem canvases.
- **Prompts:** `kg-comecar` (tarefa, descrição), `kg-registrar` (tarefa), `kg-explicar` (assunto, nós) e `kg-revisar-canvas` (id), que produzem a instrução do fluxo correspondente já com os dados do kg embutidos (por exemplo, `kg-comecar` inclui os resultados da busca como resources incorporados).
- O texto dos prompts fica em `skills/kg/prompts/*.md`, fonte única usada pelo servidor e citada pela skill, para não divergir.

## Capabilities

### New Capabilities

(nenhuma)

### Modified Capabilities

- `conhecimento-canvas/integracao-agentes`: o servidor MCP expõe resources com URIs e assinaturas, e prompts dos fluxos do kg.

## Impact

- `scripts/kglib/mcp.py`: `initialize` com `resources` (`subscribe`, `listChanged`) e `prompts`; métodos `resources/list`, `resources/templates/list`, `resources/read`, `resources/subscribe`, `resources/unsubscribe`, `prompts/list`, `prompts/get`; uma thread de observação que emite notificações com trava de escrita no stdout.
- Novos `scripts/kglib/mcp_recursos.py` (URIs, leitura, Markdown de nó) e `scripts/kglib/mcp_prompts.py`; novos arquivos `skills/kg/prompts/*.md`.
- `kg instalar` já copia a skill inteira; os prompts vão junto.
- Testes: `tests/test_kg_mcp.py` (novos métodos, notificação após escrita).
