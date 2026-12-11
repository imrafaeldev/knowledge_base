## Purpose

Motor de busca único do kg. Encontra nós, canvases e seções de canvas por relevância, tolera plurais, prefixos e erros de digitação, devolve trechos destacados e se comporta igual na CLI, no MCP e no visualizador.

## ADDED Requirements

### Requirement: Corpus unificado
A busca SHALL cobrir três naturezas de documento: **nós** (campos `titulo`, `apelidos`, `tags`, `id`, `resumo`, `detalhes` e as descrições das arestas ligadas a eles), **canvases** (`titulo`, `tags`, `descricao` e o texto legível do documento, sem metadados nem fontes) e **seções de canvas** (título, pergunta, lead e o texto dos blocos de cada seção). Os resultados SHALL ser de natureza `no` ou `canvas`. Uma seção nunca aparece sozinha: ela aparece dentro do canvas a que pertence. Arestas obsoletas MUST NOT contribuir com texto, a menos que os obsoletos sejam incluídos.

#### Scenario: Canvas encontrado pelo conteúdo
- **WHEN** um termo aparece só no texto de um bloco de uma seção de um canvas
- **THEN** o canvas aparece nos resultados com essa seção listada em `secoes`

#### Scenario: Nó encontrado pela descrição de aresta
- **WHEN** o termo aparece apenas na descrição de uma aresta ativa ligada a um nó
- **THEN** o nó aparece nos resultados

### Requirement: Normalização, radical e termos
A consulta e os documentos SHALL ser comparados sem diferenciar maiúsculas nem acentos. O texto SHALL ser quebrado em termos alfanuméricos (`id` e tags se quebram em `:`, `-` e `_`). Cada termo SHALL ser reduzido a um radical por regras de plural de português e inglês (por exemplo `wallets`→`wallet`, `notificações`→`notificacao`, `canais`→`canal`, `mensagens`→`mensagem`, `operadores`→`operador`, `policies`→`policy`), aplicadas igualmente à consulta e aos documentos. Termos com menos de 4 caracteres MUST NOT ser reduzidos, e plurais em `-ns` do inglês (`tokens`, `transactions`) MUST NOT virar `-m`.

#### Scenario: Plural encontra singular
- **WHEN** o usuário busca `wallets`
- **THEN** os resultados são os mesmos de `wallet`, com a mesma ordem

#### Scenario: Plural português com acento
- **WHEN** o usuário busca `notificações`
- **THEN** são encontrados os documentos que contêm `notificacao` ou `notificação`

### Requirement: Prefixo e tolerância a erro de digitação
Um termo da consulta com 3 caracteres ou mais SHALL casar também com termos do documento que comecem com ele (prefixo). Um termo com 4 a 7 caracteres SHALL tolerar 1 edição (inserção, remoção, troca ou transposição de letras vizinhas), e um termo com 8 ou mais SHALL tolerar 2. O casamento exato MUST pontuar mais que o prefixo, e o prefixo MUST pontuar mais que a correção, de modo que, havendo documentos com o termo exato, eles fiquem à frente.

#### Scenario: Erro de digitação
- **WHEN** o usuário busca `walet`
- **THEN** `servico:enginex-wallet` aparece nos resultados

#### Scenario: Termo sendo digitado
- **WHEN** o usuário busca `notif`
- **THEN** são encontrados os documentos com termos que começam com `notif`

#### Scenario: Exato antes de corrigido
- **WHEN** a consulta casa exatamente com um documento e só por correção com outro, e os demais campos são equivalentes
- **THEN** o documento com casamento exato vem primeiro

### Requirement: Apelidos e sinônimos
Os `apelidos` de um nó SHALL ser buscados com o peso do título. O `schema.json` do projeto MAY declarar `sinonimos`: uma lista de grupos de termos equivalentes. Um termo da consulta que pertença a um grupo SHALL casar também com os demais termos do grupo, pontuando menos que o termo digitado. Grupos MUST ter de 2 a 12 termos, e um termo inválido ou repetido SHALL ser apontado por `kg validar`.

#### Scenario: Sinônimo do projeto
- **WHEN** o `schema.json` declara o grupo `["carteira", "wallet"]` e o usuário busca `carteira`
- **THEN** `servico:enginex-wallet` aparece nos resultados

#### Scenario: Apelido do nó
- **WHEN** um nó tem o apelido `ledger` e o usuário busca `ledger`
- **THEN** esse nó vem à frente dos que só citam `ledger` no resumo

### Requirement: Relevância
Os resultados SHALL ser ordenados por uma pontuação de relevância que:
- considera a frequência do termo, a raridade dele no corpus e o tamanho de cada campo;
- respeita os pesos dos campos (título e apelidos > tags > id > resumo e descrição > detalhes, conteúdo e arestas);
- soma um bônus quando a consulta inteira é igual ao título, a um apelido ou ao slug do `id`;
- favorece levemente os nós com mais ligações.

A ordem MUST ser determinística. Os empates SHALL ser resolvidos pelo maior nível de ciclo de vida e depois pelo `id`. A `pontuacao` SHALL ser exposta com 4 casas decimais.

#### Scenario: Entidade central primeiro
- **WHEN** o usuário busca `wallet` num grafo com o serviço `enginex-wallet` e conceitos que só citam wallet entre outras palavras
- **THEN** `servico:enginex-wallet` é o primeiro resultado

#### Scenario: Ordem estável
- **WHEN** a mesma consulta é repetida sobre os mesmos dados
- **THEN** os resultados e a ordem são idênticos

### Requirement: Todos os termos primeiro, parciais quando faltar
Quando algum documento contiver todos os termos da consulta (exatos, por radical, prefixo, correção ou sinônimo), a busca SHALL devolver apenas esses documentos. Quando nenhum os contiver, a busca SHALL devolver os documentos com o maior número de termos encontrados, ordenados pela quantidade de termos e depois pela pontuação, e SHALL informar os termos que nenhum resultado contém (`termosAusentes`). Uma consulta vazia SHALL devolver os documentos na ordem de desempate, sem pontuação de termos.

#### Scenario: Termo sem correspondência
- **WHEN** o usuário busca `notificacao xyzinexistente`
- **THEN** a busca devolve os documentos com `notificacao` e informa `termosAusentes: ["xyzinexistente"]`

#### Scenario: Nenhum termo encontrado
- **WHEN** nenhum termo da consulta existe no corpus
- **THEN** a lista de resultados é vazia e `termosAusentes` contém todos os termos

### Requirement: Trechos destacados
Cada resultado SHALL trazer um `trecho`: até cerca de 160 caracteres do campo que melhor explica o casamento, com reticências quando cortado e com cada palavra casada delimitada por `«` e `»`. O texto original (com acentos e maiúsculas) SHALL ser preservado. O resultado SHALL dizer de que campo saiu o trecho (`campoTrecho`). Quando nenhum campo textual casar (por exemplo, uma consulta vazia), o trecho SHALL ser o início do resumo ou da descrição. Cada seção listada num canvas SHALL trazer seu próprio trecho.

#### Scenario: Trecho com acento preservado
- **WHEN** o usuário busca `saque` e o resumo do nó diz "Saque só é permitido com KYC aprovado."
- **THEN** o trecho é "«Saque» só é permitido com KYC aprovado." e `campoTrecho` é `resumo`

### Requirement: Filtros
A busca SHALL aceitar os filtros `natureza` (`no`, `canvas`), `tipo`, `tag`, `tarefa`, `repo`, `status` e `dominio`, além de `incluir_obsoletos` e `limite` (padrão 20). `tag` e `tarefa` SHALL valer para nós e canvases. `tipo`, `repo`, `status` e `dominio` descrevem nós, e com qualquer um deles presente os canvases MUST ficar de fora. Por padrão, nós obsoletos MUST ser excluídos. Os filtros MUST NOT alterar a pontuação dos documentos que passam neles.

#### Scenario: Só nós
- **WHEN** a busca é feita com `natureza: "no"`
- **THEN** nenhum canvas aparece, e a ordem dos nós é a mesma da busca sem esse filtro

#### Scenario: Filtro de tipo exclui canvases
- **WHEN** a busca é feita com `tipo: servico`
- **THEN** só aparecem nós do tipo `servico`

### Requirement: Contrato de saída para agentes
`kg buscar --json` e a ferramenta MCP `kg_buscar` SHALL devolver o mesmo objeto:
- `resultados`: a lista ordenada;
- `termosAusentes`;
- `parcial` (booleano): verdadeiro quando os resultados não contêm todos os termos;
- `total`: a quantidade antes do limite.

Todo resultado SHALL trazer `natureza`, `id`, `titulo`, `resumo`, `pontuacao`, `trecho`, `campoTrecho` e `link` (o fragmento do visualizador, `#sel=<id>` para nós e `#c=<id>` para canvases). Um nó SHALL trazer também `tipo`, `status`, `vencido`, `nivel` e `dominio`. Um canvas SHALL trazer `estado`, `tags`, `nos` e `secoes`: até 3 seções que casaram, cada uma com `id`, `titulo`, `trecho` e `link` (`#c=<id>&secao=<secao>`). A saída humana de `kg buscar` SHALL mostrar a natureza, o trecho e os termos ausentes. `kg canvas buscar` e `canvas_buscar` SHALL usar o mesmo motor com `natureza: "canvas"` e manter os campos de resumo atuais de cada canvas.

#### Scenario: Busca pelo MCP
- **WHEN** um agente chama `kg_buscar` com `{"consulta": "saque kyc"}`
- **THEN** recebe `resultados` com nós e canvases, cada um com `natureza`, `trecho` e `link`, e o conteúdo é igual ao de `kg buscar saque kyc --json`

#### Scenario: Canvas com seções
- **WHEN** a consulta casa com duas seções de um canvas
- **THEN** o resultado do canvas traz essas duas seções em `secoes`, cada uma com link `#c=<id>&secao=<secao>`

### Requirement: Paridade entre CLI e visualizador
A busca do visualizador e a da CLI MUST produzir os mesmos resultados, na mesma ordem, com a mesma pontuação, os mesmos trechos e os mesmos termos ausentes para o mesmo corpus, os mesmos sinônimos e o mesmo instante. Uma fixture compartilhada com nós, arestas, canvases, apelidos e sinônimos SHALL verificar isso nos dois lados.

#### Scenario: Fixture compartilhada
- **WHEN** as consultas da fixture são executadas na CLI e no visualizador
- **THEN** os `id`, a ordem, a `pontuacao`, os `trecho` e os `termosAusentes` são idênticos aos esperados

### Requirement: Desempenho
A busca MUST responder em menos de 300 ms num corpus de 2.000 nós e 200 canvases, na CLI e no visualizador, sem dependências externas nem arquivos de índice persistidos.

#### Scenario: Corpus grande sintético
- **WHEN** uma consulta de dois termos é feita num corpus sintético de 2.000 nós e 200 canvases
- **THEN** o resultado chega em menos de 300 ms
