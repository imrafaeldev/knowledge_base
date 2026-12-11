## Why

Hoje cada item do grafo envelhece sozinho: quando uma fonte muda, só o nó que a cita vira `suspeito`, e uma revalidação `alterado` não diz nada aos nós que se apoiam nele. Assim, um agente lê `regra-negocio:x` corrigida ontem e continua confiando em `servico:y`, que "aplica" a versão antiga da regra. A única propagação existente é `invalido` → arestas `obsoleto`. Como o kg é operado só por agentes e cada leitura deve confirmar o que está duvidoso, a suspeita precisa chegar a quem depende do fato que mudou.

## What Changes

- Quando um item passa a `suspeito` (verificação de fontes) ou é revalidado como `alterado` ou `invalido`, as **arestas que o tocam** passam a `suspeito`, e os **nós dependentes** (pela direção semântica da relação) também, com a divergência `dependencia: <id>`.
- As relações que propagam, e em que direção, ficam no `schema.json` (`ciclo.propagacao`), com um padrão sensato (`depende-de`, `implementa`, `aplica-regra`, `decidido-por`, `consome`, `chama`). `relacionado-a` e `parte-de` não propagam.
- A propagação tem **um salto** por padrão (`ciclo.profundidadePropagacao`), para não varrer o grafo inteiro.
- **Alarme falso se desfaz sozinho:** se o item de origem ficou suspeito por fonte alterada e é revalidado como `inalterado`, as suspeitas que só existiam por causa dele são retiradas, e os itens voltam ao status anterior. Quando a origem mudou de fato (`alterado`, `invalido`, conteúdo atualizado), o dependente só sai da suspeita ao ser revalidado.
- Canvases que citam um nó suspeito (direto ou por propagação) passam a informar `apoioSuspeito` com os nós em dúvida, sem mudar o `estado` do canvas.
- O resultado de `kg_revalidar`, `kg verificar-fontes` e `kg manutencao` lista os itens que receberam suspeita propagada.

## Capabilities

### New Capabilities

(nenhuma)

### Modified Capabilities

- `grafo-conhecimento/ciclo-de-vida`: nova regra de propagação de suspeita a arestas e dependentes, e retirada automática quando a origem se confirma.
- `conhecimento-canvas/armazenamento`: canvases expõem os nós citados que estão sob suspeita.

## Impact

- `scripts/kglib/ciclo.py`, `scripts/kglib/modelo.py` (`revalidar_item`), `scripts/kglib/busca.py` (`verificar_fontes`), `scripts/kglib/canvas.py` (`resumo`, `verificar`).
- `knowledge/schema.json` e `data/*/schema.json`: campos opcionais `ciclo.propagacao` e `ciclo.profundidadePropagacao` (ausentes = padrão).
- Saída JSON de `kg_revalidar` / `revalidar` ganha `suspeitasPropagadas`; não remove campos.
- Leitor: selo "apoio suspeito" no cabeçalho do canvas.
- Testes: `tests/test_kg_ciclo.py`, `tests/test_kg_canvas.py`.
