## Why

As leituras do MCP devolvem objetos inteiros: `kg_mostrar` traz o bloco `ciclo` com histórico, todas as relações e canvases; `canvas_obter` devolve o canvas completo com `impressoes` e `historico`, mesmo quando o agente só quer uma seção (a skill até manda "ler direto a seção com `canvas_obter`", mas a ferramenta só aceita `id`). Em sessões longas, o agente relê o mesmo canvas várias vezes para checar a revisão antes de atualizar e paga o documento inteiro a cada vez. Contexto é o recurso mais caro de um agente, e o kg o gasta sem necessidade.

## What Changes

- **Projeção de campos:** `kg_mostrar`, `kg_vizinhos`, `kg_buscar`, `canvas_obter` e `canvas_listar` aceitam `campos` (lista de caminhos de topo, ex.: `["titulo","resumo","fontes"]`) e devolvem só eles, mais o id.
- **Formato compacto:** `formato: "compacto"` remove campos de sistema volumosos (`ciclo.historico`, `impressoes`, `historico` de canvas) e resume `ciclo` em `status`, `nivel` e `validadoEm`.
- **Leitura por seção:** `canvas_obter` aceita `secao` (uma ou várias) e devolve só essas seções, com título, revisão e fontes do canvas.
- **Leitura condicional:** todo item lido traz `etag` (hash do conteúdo). Com `se_diferente_de: <etag>`, a leitura devolve só `{inalterado: true, etag, revisao}` quando nada mudou.
- **Paginação:** `kg_buscar`, `kg_pendentes`, `canvas_listar` e `kg_vizinhos` aceitam `cursor` e devolvem `proximoCursor` quando há mais resultados.
- **Campos longos truncados sob pedido:** `max_caracteres` corta `detalhes` e textos de blocos, marcando `truncado: true` e o tamanho original.
- Sem parâmetros novos, as respostas continuam exatamente como hoje.

## Capabilities

### New Capabilities

(nenhuma)

### Modified Capabilities

- `conhecimento-canvas/integracao-agentes`: leituras com projeção, formato compacto, leitura por seção, leitura condicional por etag, paginação e truncamento.

## Impact

- Novo `scripts/kglib/resposta.py` (projeção, compactação, etag, truncamento, cursores) aplicado em `scripts/kglib/mcp.py` e nas opções equivalentes da CLI (`--campos`, `--formato`, `--secao`, `--se-diferente-de`, `--cursor`, `--max-caracteres`) em `scripts/kg.py`.
- `scripts/kglib/servico.py`: `canvas_obter` por seção; listagens com cursor.
- Compatível: o comportamento padrão não muda.
- Skill: orientação de leitura econômica (compacto + seção + etag antes de atualizar).
- Testes: novo `tests/test_kg_resposta.py`, `tests/test_kg_mcp.py`.
