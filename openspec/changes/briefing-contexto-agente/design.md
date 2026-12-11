## Context

A busca unificada (`busca.buscar_tudo`) já ranqueia nós e canvases com trechos; `busca.vizinhos` devolve vizinhança; `fontes` tem `repo` e `caminho`. O MCP devolve o mesmo JSON da CLI.

## Goals / Non-Goals

**Goals:** um ponto de entrada barato e suficiente; determinismo (testável e cacheável pelo agente).

**Non-Goals:** resumir com modelo de linguagem; substituir `kg_mostrar` (os detalhes completos continuam sob demanda).

## Decisions

1. **Ranking combinado:** pontuação = BM25 normalizado da consulta (0–1) + 0.8 se uma fonte cita o arquivo exato, 0.4 se cita o diretório + 0.5 se é da tarefa; empate por grau do nó e id. Vizinhos entram com 0.5 × a pontuação do nó de origem × proximidade da aresta.
2. **Arquivos aceitam `repo/caminho` ou caminho relativo ao workspace**; a correspondência normaliza para `(repo, caminho)` como em `fontes.normalizar`.
3. **Forma compacta fixa** dos nós (sem `ciclo`, `detalhes`, históricos), para que o custo por nó seja previsível; `detalhes` fica para `kg_mostrar`.
4. **Estimativa de tokens por caracteres/4** sobre o JSON serializado de cada item; simples, sem dependência de tokenizador, conservadora o bastante para português.
5. **`atencao` fora do orçamento** porque é a informação que mais evita erro (fato vencido usado como verdade).

6. **Consulta em linguagem natural:** palavras vazias (PT/EN) saem da consulta e o corte "todos os termos primeiro" da busca é desligado (`sem_corte`); a pontuação vira `pontuação × termos cobertos ÷ termos`, normalizada pela maior. Um candidato da consulta precisa cobrir pelo menos metade dos termos (teto de ⌈n/2⌉; 1–2 termos: 1) e ter pontuação normalizada ≥ 0.2; os demais só aumentam `abaixoDaRelevancia` (o orçamento é teto, não meta). Canvases entram com 0.8×; nós extraídos com 0.5× (máximo 5, o resto só contado).
7. **Vizinhança contida:** só semeiam vizinhos os nós com pelo menos 50% da maior pontuação (no máximo 8), até 3 vizinhos por semente, por proximidade. Nós citados pelos 3 canvases mais bem ranqueados entram com 0.3× a pontuação do canvas. Cada nó leva `motivo`.
8. **Preenchimento:** itens entram em ordem de relevância; as relações de cada nó com os já incluídos contam no orçamento (relações só entre nós incluídos). Se algo não couber, 12% do orçamento é reservado a `omitidos` (máx. 60, com `natureza`). `orcamento` fora da faixa é ajustado.
9. **`atencao` compacta e limitada** (15 itens, suspeitos primeiro) porque fica fora do orçamento.

## Risks / Trade-offs

- [Pacote "bom o bastante" desencoraja consultas mais profundas] → `omitidos` e a skill deixam explícito como aprofundar.
- [Pesos mal calibrados] → `tests/apoio/qualidade_busca.py` ganha um modo para inspecionar o pacote de consultas reais do enginex.
