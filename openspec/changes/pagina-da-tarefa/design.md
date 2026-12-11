## Context

Tarefas são tags `tarefa-<id>` (`modelo.tag_tarefa`); `busca.py` já filtra por elas. O visualizador já tem uma página separada (`busca.html` + `pagina-busca.js`) servida pelo mesmo servidor, que é o modelo a seguir.

## Goals / Non-Goals

**Goals:** uma implementação dos dados (Python) usada pela CLI, MCP e página; Markdown idêntico em todos os canais.

**Non-Goals:** publicar diretamente em GitHub/Jira (o agente cola o Markdown com as ferramentas que já tem); editar a tarefa.

## Decisions

1. **Dados montados no Python e servidos como JSON/Markdown**, em vez de recalcular no navegador: garante que a página e o relatório do agente não divergem, e evita duplicar lógica em JS.
2. **Grupos fixos por tipo** (decisões primeiro): é o que quem consulta procura primeiro; tipos novos caem em "conhecimento".
3. **Links absolutos para o visualizador** no Markdown usam a URL local (`http://127.0.0.1:8765/<projeto>/...`); como o relatório vai para fora, ele também traz, para cada nó, o id e a fonte, para que faça sentido sem o visualizador.
4. **Registro de tarefas opcional:** se existir a chave `tarefas` no grafo (mudança `consolidar-tarefa-encerrada`), estado e sínteses aparecem; o código lê a chave se presente, sem depender da outra mudança.

## Risks / Trade-offs

- [Tarefa com centenas de nós] → grupos mostram 50 itens com "ver todos" que aplica o filtro da tarefa no grafo; o Markdown lista até 30 por grupo e informa o total.
