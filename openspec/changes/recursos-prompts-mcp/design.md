## Context

`mcp.servir` é um laço síncrono que lê uma linha JSON-RPC do stdin e escreve a resposta no stdout; `initialize` anuncia só `tools`. O grafo e os canvases são arquivos que outros processos (CLI, outros agentes) também gravam.

## Goals / Non-Goals

**Goals:** usar as primitivas certas do MCP para conteúdo e fluxos; avisar quando algo assinado muda.

**Non-Goals:** escrita via resources (escrita continua nas ferramentas); `completion` de argumentos; sampling.

## Decisions

1. **Markdown para nós, JSON para canvases:** nós são lidos por humanos e modelos como texto; canvases são DSL que o agente pode editar e reenviar, então JSON preserva a estrutura.
2. **Observação por `mtime`** do `graph.json` e de `canvas/*.json` numa thread daemon, ligada só quando há assinaturas; ao mudar, recalcula o etag (hash do conteúdo) apenas dos resources assinados para decidir o que notificar.
3. **Trava de escrita no stdout** compartilhada entre o laço de respostas e a thread de notificações, garantindo uma mensagem por linha.
4. **Prompts em arquivos Markdown** dentro da skill: a mesma fonte para o servidor e para a leitura humana; o servidor substitui marcadores simples (`{{descricao}}`) e acrescenta os resources incorporados.
5. **Projeto na URI** (`kg://<projeto>/...`), para que um host com servidores de dois projetos não confunda os conteúdos.

## Risks / Trade-offs

- [Host que não suporta resources ou prompts] → as ferramentas continuam iguais; a capacidade extra é ignorada.
- [Muitas assinaturas] → limite de 100 por sessão; acima disso, `resources/subscribe` devolve erro.
