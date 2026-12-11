## Context

As escritas passam por `servico.py` (grafo) e `canvas.py` (canvases), sempre sob trava e com escrita atômica. O servidor (`servidor.py`) só serve GET. O visualizador carrega `graph.json` e mantém o estado na URL (`estado.js`).

## Goals / Non-Goals

**Goals:** histórico completo e barato, independente do git; uma visão de leitura do período para pessoas; consulta para agentes.

**Non-Goals:** desfazer mudanças a partir do diário; guardar valores antigos (isso é da `comparar-canvases-revisoes` para canvases e do git para o grafo).

## Decisions

1. **Diário próprio em vez de `git log`:** captura escritas não commitadas e tem autor/sessão de agente (o git tem o autor humano). Alternativa descartada: derivar do git, que perde as escritas fora de commit.
2. **JSONL mensal:** acréscimo barato, diffs pequenos no git, leitura por período abre só os meses necessários.
3. **Só nomes de campos**, nunca valores: o diário não duplica conteúdo (e não pode vazar segredo confirmado num campo).
4. **Gravação depois do commit da transação**, dentro da mesma trava, com `open(..., "a")` + `fsync`. Se o processo morrer entre as duas, perde-se o evento, não o dado; `kg validar` não depende do diário.
5. **Rota com filtro no servidor**, para o visualizador não baixar o histórico inteiro.
6. **Marcas por forma no grafo** (anel para criado, contorno tracejado para alterado, ponto para revalidado), coerentes com a exigência de acessibilidade do visualizador.

## Risks / Trade-offs

- [Diário cresce sem limite] → um mês típico tem poucas centenas de linhas; se passar de 5 MB, a consulta continua lendo só os meses do período.
- [Conflito de merge em arquivo append-only] → linhas independentes; um merge que concatena as duas versões continua válido (a consulta ordena por `em`).
