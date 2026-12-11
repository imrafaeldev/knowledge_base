## Why

Para começar uma tarefa, a skill manda o agente buscar, pedir vizinhos dos nós relevantes, mostrar os que interessam e ler seções de canvas: quatro a dez chamadas, cada uma com JSON completo, antes de olhar uma linha de código. Isso gasta contexto com campos que o agente não usa (ciclo inteiro, impressões, históricos), e o agente para cedo, pulando justamente a vizinhança e os canvases. Falta uma chamada única que devolva **o que importa para esta tarefa, dentro de um orçamento**.

## What Changes

- Nova ferramenta `kg_contexto` (CLI `kg contexto`) que recebe qualquer combinação de `consulta` (texto da tarefa), `arquivos` (caminhos que o agente vai tocar), `tarefa` e `orcamento` (em tokens estimados, padrão 3000) e devolve um **pacote** ordenado por relevância:
  - `nos`: os nós centrais em forma compacta (id, tipo, título, resumo, status efetivo, fonte principal);
  - `relacoes`: as arestas entre eles e para vizinhos diretos, com a descrição;
  - `secoes`: os trechos das seções de canvas que casam, com link;
  - `atencao`: itens do pacote vencidos, suspeitos ou com apoio suspeito, que o agente deve confirmar na fonte antes de usar;
  - `lacunas`: termos da consulta que não existem no kg e arquivos sem nenhum conhecimento registrado;
  - `omitidos`: ids que ficaram de fora por orçamento, para pedir depois com `kg_mostrar`.
- O pacote é **determinístico** para a mesma entrada e o mesmo grafo, e respeita o orçamento por construção (estimativa de 4 caracteres por token).
- A skill passa a recomendar `kg_contexto` como o primeiro passo de qualquer tarefa, no lugar da sequência buscar → vizinhos → mostrar.

## Capabilities

### New Capabilities

- `grafo-conhecimento/contexto-agente`: pacote de contexto para agentes, combinando busca, fontes por arquivo, tarefa e vizinhança sob um orçamento.

### Modified Capabilities

(nenhuma)

## Impact

- Novo `scripts/kglib/contexto.py` (reaproveita `busca.buscar_tudo`, `busca.vizinhos`, `busca.textos_canvas`); `scripts/kglib/servico.py`, `scripts/kglib/mcp.py`, `scripts/kg.py`.
- `skills/kg/SKILL.md`: fluxo de trabalho, passo 1.
- Sem mudança de dados.
- Testes: novo `tests/test_kg_contexto.py`, `tests/test_kg_mcp.py`.
