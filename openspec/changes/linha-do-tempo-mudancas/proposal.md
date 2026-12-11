## Why

Quem consulta o kg não tem como responder "o que os agentes aprenderam desde ontem?" ou "o que mudou nesta semana no domínio carteira?". O grafo só mostra o estado atual. Os históricos ficam espalhados (`ciclo.historico` truncado em 10 entradas, `historico` de cada canvas) e o git só registra o que foi commitado; hoje há muito trabalho de agente fora de commit. Os próprios agentes também se beneficiam: ao começar uma sessão, saber o que outras sessões mudaram evita refazer trabalho.

## What Changes

- **Diário de mudanças:** toda escrita (nó, aresta, canvas, revalidação, manutenção) acrescenta um evento a um diário append-only em `data/<projeto>/diario/<AAAA-MM>.jsonl`: instante, operação, item, natureza, autor, sessão, tarefa e os campos que mudaram.
- `kg_mudancas` (CLI `kg mudancas --desde <data|duração> [--dominio] [--tarefa] [--por]`) resume o período: criados, alterados, revalidados, obsoletos, por tipo e por domínio.
- **Linha do tempo no visualizador** (só leitura): um controle "Mudanças" escolhe o período (24 h, 7 dias, 30 dias, desde uma data). O grafo destaca os nós criados, alterados e revalidados com marcas distintas e atenua o resto; um painel lista os eventos agrupados por dia, e clicar num evento foca o item. O período fica na URL.
- O servidor local expõe o diário filtrado por período (rota só leitura).

## Capabilities

### New Capabilities

- `grafo-conhecimento/diario`: registro append-only de cada escrita e consulta de mudanças por período.

### Modified Capabilities

- `grafo-conhecimento/visualizador-exploracao`: modo "Mudanças", com destaque do período no grafo e lista de eventos.

## Impact

- Novo `scripts/kglib/diario.py`; chamadas em `scripts/kglib/servico.py` (todas as escritas) e `scripts/kglib/canvas.py`.
- `scripts/kglib/servidor.py`: rota `GET /diario.json?desde=&ate=` (e por projeto).
- Visualizador: novo módulo `knowledge/viewer/mudancas.js`, integração em `ui.js`, `render.js`, `estado.js`.
- Volume: um evento por escrita (algumas centenas por semana no ritmo atual), em arquivos mensais versionados.
- Testes: novo `tests/test_kg_diario.py`, `tests/test_kg_servidor.py`, novo `tests/viewer/test_mudancas.mjs`.
