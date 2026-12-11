## ADDED Requirements

### Requirement: Projeção e formato compacto
As leituras `kg_mostrar`, `kg_vizinhos`, `kg_buscar`, `canvas_obter` e `canvas_listar` SHALL aceitar `campos` (nomes de campos de topo do item) e `formato` (`completo`, padrão, ou `compacto`). Com `campos`, a resposta MUST conter apenas esses campos e o `id` de cada item; campos inexistentes MUST ser ignorados e listados em `camposIgnorados`. Com `compacto`, MUST ser omitidos `ciclo.historico`, `impressoes` e o `historico` de canvases, e `ciclo` MUST ser resumido em `status` efetivo, `nivel` e `validadoEm`. Sem esses parâmetros, as respostas MUST permanecer iguais às atuais.

#### Scenario: Só o essencial de um nó
- **WHEN** o agente chama `kg_mostrar` com `formato: "compacto"` e `campos: ["titulo","resumo","fontes","relacoes"]`
- **THEN** recebe id, título, resumo, fontes e relações, sem o histórico do ciclo

#### Scenario: Compatibilidade
- **WHEN** o agente chama `kg_mostrar` só com `id`
- **THEN** a resposta é idêntica à anterior a esta mudança

### Requirement: Leitura de canvas por seção
`canvas_obter` SHALL aceitar `secao` (um id ou uma lista de ids) e devolver `id`, `titulo`, `revisao`, `estado`, `fontes`, `nos` e somente as seções pedidas, na ordem do documento. Uma seção inexistente MUST resultar em erro que lista as seções do canvas.

#### Scenario: Ler a seção apontada pela busca
- **WHEN** a busca aponta a seção `riscos` do canvas `carteira-saque` e o agente chama `canvas_obter` com `secao: "riscos"`
- **THEN** recebe só essa seção com a revisão atual do canvas

### Requirement: Leitura condicional por etag
Todo item devolvido por `kg_mostrar` e `canvas_obter` SHALL trazer `etag`, um hash do conteúdo do item que muda sempre que qualquer campo gravado muda. Com `se_diferente_de` igual ao etag atual, a resposta MUST ser apenas `{inalterado: true, etag}` e, para canvases, também `revisao`.

#### Scenario: Conferir antes de atualizar
- **WHEN** o agente leu o canvas com etag `e1`, ninguém o alterou, e ele chama `canvas_obter` com `se_diferente_de: "e1"`
- **THEN** recebe `{inalterado: true, etag: "e1", revisao: 7}`

### Requirement: Paginação e truncamento
`kg_buscar`, `kg_pendentes`, `canvas_listar` e `kg_vizinhos` SHALL devolver `proximoCursor` quando houver mais resultados que o `limite`, e aceitar `cursor` para continuar na mesma ordem. O cursor MUST ser opaco e, se o grafo mudou desde a primeira página, a resposta MUST trazer `grafoAlterado: true`. As leituras SHALL aceitar `max_caracteres`, que corta `detalhes` e os textos de blocos de canvas acima do limite, marcando cada campo cortado com `truncado: true` e o tamanho original.

#### Scenario: Segunda página da busca
- **WHEN** a busca tem 45 resultados, o agente pede `limite: 20` e depois repete com o `proximoCursor`
- **THEN** recebe os resultados 21 a 40 e um novo `proximoCursor`

#### Scenario: Detalhes longos
- **WHEN** o agente mostra um nó com 6 000 caracteres de detalhes e `max_caracteres: 1000`
- **THEN** `detalhes` vem com 1 000 caracteres, `truncado: true` e o tamanho original
