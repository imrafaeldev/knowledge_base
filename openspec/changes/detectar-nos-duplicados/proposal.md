## Why

O kg só impede duplicata de **id**: dois agentes que registram o mesmo fato com slugs diferentes (`conceito:pool-de-dominios` e `conceito:pool-dominios-tenant`) criam dois nós, cada um com metade das arestas e das fontes. Com vários agentes (opencode, claude) gravando em paralelo, sem leitura prévia obrigatória, o grafo incha de conceitos parecidos (114 `conceito` e 48 `pesquisa` no enginex), a busca devolve resultados redundantes e a revalidação de um não atualiza o outro.

## What Changes

- `kg_adicionar_no` compara o nó novo com os existentes (título, apelidos e resumo). Acima de um limiar alto, a criação é **recusada** com `NO_PROVAVEL_DUPLICADO`, listando os candidatos e a dica de atualizar o existente. Numa faixa intermediária, o nó é criado com um aviso e os candidatos.
- O agente que tem certeza de que é outro fato informa `distinto_de: [<ids>]` com uma nota; a distinção fica gravada e o par não volta a ser apontado.
- Nova operação **fundir nós** (`kg_fundir`, CLI `kg fundir <manter> <absorver>`): move arestas, mescla fontes, tags e apelidos (o título absorvido vira apelido), marca o absorvido como `obsoleto` com `fundidoEm: <manter>` e cria a aresta `substitui`.
- `kg_mostrar` passa a trazer `possiveisDuplicatas` quando houver, para o agente que lê corrigir na hora; `kg_mostrar` de um nó fundido indica `fundidoEm`.
- `kg manutencao --duplicatas` lista pares prováveis em todo o grafo; `kg canvas verificar` marca como desatualizado o canvas que cita nó fundido.

## Capabilities

### New Capabilities

(nenhuma)

### Modified Capabilities

- `grafo-conhecimento/modelo`: detecção de quase duplicatas na criação e na leitura, registro de distinção e fusão de nós.

## Impact

- `scripts/kglib/modelo.py` (`adicionar_no`, nova `fundir`), novo `scripts/kglib/similaridade.py` (reaproveita `busca.radicais`), `scripts/kglib/servico.py`, `scripts/kglib/mcp.py`, `scripts/kg.py`, `scripts/kglib/canvas.py` (`verificar`).
- Nó: campos opcionais `distintoDe` (lista de ids) e `fundidoEm` (id).
- Comportamento: criação pode ser recusada por similaridade (novo código de erro). Agentes já seguem erros com `codigo`/`dica`.
- Testes: `tests/test_kg_modelo.py`, `tests/test_kg_canvas.py`, `tests/test_kg_mcp.py`.
