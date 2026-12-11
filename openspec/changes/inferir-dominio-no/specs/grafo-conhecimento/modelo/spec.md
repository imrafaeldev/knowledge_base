## ADDED Requirements

### Requirement: Inferência de domínio
Quando um nó é criado sem `dominio` e sem a marcação explícita de "sem domínio", ou quando um nó sem domínio ganha uma aresta, o sistema SHALL inferir um domínio a partir de: repositórios das fontes do nó mapeados em `dominios[].repos` do schema, domínios dos vizinhos (ponderados pela proximidade da aresta), domínios dos outros nós da mesma tarefa e semelhança do título e resumo com a `descricao` de cada domínio. Se o melhor domínio tiver confiança ≥ 0.6 e vantagem ≥ 0.2 sobre o segundo, o sistema MUST gravá-lo com `dominioOrigem: "inferido"` e informar na resposta `dominioInferido` com o motivo. A inferência MUST NOT contar como revalidação. Um domínio informado pelo agente MUST prevalecer e ser gravado com `dominioOrigem: "declarado"`.

#### Scenario: Fonte em repositório mapeado
- **WHEN** um agente cria um nó com fonte `codigo:enginex-wallet:internal/ledger/saldo.go` sem domínio, e o schema mapeia `enginex-wallet` para `carteira`
- **THEN** o nó é gravado com `dominio: carteira` e `dominioOrigem: inferido`, e a resposta traz `dominioInferido` com o motivo "repositório enginex-wallet"

#### Scenario: Sinais empatados
- **WHEN** os sinais apontam para `plataforma` e `infraestrutura` com confiança parecida
- **THEN** o nó é gravado sem domínio e a resposta traz `dominioSugerido` com os dois candidatos

#### Scenario: Conflito entre repositório e tarefa
- **WHEN** o repositório da fonte aponta para `carteira`, mas a maioria clara (>= 3 nós e >= 70%) dos nós da mesma tarefa é de `infraestrutura`
- **THEN** o nó é gravado com `dominio: infraestrutura` e `dominioOrigem: inferido`, e o motivo diz que o repositório diverge; sem maioria clara o nó fica sem domínio e a resposta traz `dominioSugerido` com os dois

#### Scenario: Escolha explícita de não ter domínio
- **WHEN** um nó foi criado com "sem domínio" explícito e depois ganha arestas para nós de `carteira`
- **THEN** o nó continua sem domínio

#### Scenario: Ligação completa a inferência
- **WHEN** um nó criado sem domínio e sem sinais é ligado por `depende-de` a dois nós de `carteira`
- **THEN** o nó passa a `dominio: carteira`, `dominioOrigem: inferido`, e a resposta do `ligar` informa a inferência

### Requirement: Sugestão de domínio na leitura e inferência em lote
`kg_mostrar` de um nó sem domínio (e sem a marcação explícita) SHALL incluir `dominioSugerido` com até dois candidatos, confiança e motivo, sem gravar o grafo. A manutenção SHALL oferecer a inferência em lote para todos os nós sem domínio, aplicando as mesmas regras de limiar e relatando os nós classificados e os que ficaram sem domínio.

#### Scenario: Lote sobre o grafo atual
- **WHEN** o agente roda `kg manutencao --inferir-dominios --json`
- **THEN** a resposta lista `classificados` (id, domínio, motivo) e `semClassificacao` (id, candidatos), e só os classificados mudam no `graph.json`

#### Scenario: Lote independente da ordem
- **WHEN** o lote roda sobre o mesmo grafo com os nós em ordens diferentes
- **THEN** o resultado é o mesmo, e nós classificados pela própria execução não contam como vizinhos nem como nós da tarefa dos demais

#### Scenario: Validação do mapa de repositórios
- **WHEN** um repositório aparece em dois domínios em `dominios[].repos`, ou em `dominios[].repos` e em `reposSemDominio`
- **THEN** `kg validar` falha e indica o repositório repetido; repositórios em `reposSemDominio` não geram aviso de repositório sem domínio mapeado
