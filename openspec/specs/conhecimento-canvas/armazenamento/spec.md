# conhecimento-canvas/armazenamento Specification

## Purpose
Persiste os canvases do kg ao lado do grafo, com revisões otimistas entre agentes, histórico, vínculo rastreável com nós e fontes e detecção de desatualização.

## Requirements

### Requirement: Um arquivo por canvas, determinístico
Cada canvas SHALL ser persistido em `data/<projeto>/canvas/<id>.json`, em que `<id>` é um slug kebab-case (até 80 caracteres) derivado do título ou informado. O arquivo MUST ser serializado de forma determinística (chaves ordenadas, indentação fixa, quebra de linha final), e a escrita MUST ser atômica e protegida por trava contra escritas concorrentes, como no grafo.

#### Scenario: Id derivado do título
- **WHEN** o agente cria um canvas com título "Fluxo de Saque" sem informar id
- **THEN** o arquivo `data/<projeto>/canvas/fluxo-de-saque.json` é criado com `id` igual a `fluxo-de-saque`

#### Scenario: Id já usado
- **WHEN** o agente cria um canvas cujo id já existe
- **THEN** a criação falha com código `CANVAS_JA_EXISTE` e a dica sugere `kg canvas atualizar`

### Requirement: Metadados atribuídos pelo sistema
Na criação, o sistema SHALL definir `id`, `revisao` = 1, `criadoEm`, `atualizadoEm`, `criadoPor` e `atualizadoPor` (de `--por` ou `$KG_AGENTE`, senão `desconhecido`) e acrescentar uma entrada ao `historico` (`revisao`, `em`, `por`, `nota`). O histórico SHALL guardar as últimas 20 entradas.

#### Scenario: Criação registra autoria
- **WHEN** `KG_AGENTE=codex kg canvas criar --de-json doc.json --nota "primeira versão"` é executado
- **THEN** o canvas tem `revisao` 1, `criadoPor` e `atualizadoPor` iguais a `codex` e uma entrada de histórico com a nota

### Requirement: Atualização com revisão otimista
A atualização SHALL receber um patch com campos de topo do documento (`titulo`, `descricao`, `tema`, `blocos`, `secoes`, `nos`, `fontes`, `tags` e os campos de topo das demais capacidades). Cada campo enviado substitui o anterior por inteiro; `null` remove um campo opcional; campos omitidos são preservados. A revisão esperada (`--revisao N`) MUST ser informada e, se não for a atual, a atualização falha com `CANVAS_REVISAO_CONFLITANTE`, informando a revisão atual. O documento resultante MUST ser revalidado inteiro; se falhar, nada é gravado e a revisão não avança. Um patch que não muda nada MUST NOT avançar a revisão.

#### Scenario: Dois agentes editam ao mesmo tempo
- **WHEN** o agente A atualiza a revisão 3 e, em seguida, o agente B envia um patch esperando a revisão 3
- **THEN** o patch de B é recusado com `CANVAS_REVISAO_CONFLITANTE` e a mensagem informa a revisão atual 4

#### Scenario: Patch inválido
- **WHEN** um patch introduz um bloco com id duplicado
- **THEN** a atualização falha, o arquivo continua byte a byte igual e a revisão continua a mesma

### Requirement: Vínculo com o grafo
O campo `nos` SHALL listar ids de nós do kg que o canvas explica. Na gravação, todo id MUST existir no grafo do projeto, e o sistema SHALL guardar, para cada nó, uma impressão (hash) do seu conteúdo (`titulo`, `resumo`, `detalhes`). `kg mostrar <no>` e a listagem de canvases SHALL permitir descobrir os canvases ligados a um nó.

#### Scenario: Descobrir canvases de um nó
- **WHEN** existe um canvas com `nos: ["servico:enginex-wallet"]` e o agente roda `kg canvas listar --no servico:enginex-wallet`
- **THEN** a listagem traz esse canvas

### Requirement: Fontes rastreáveis no canvas
O campo `fontes` SHALL aceitar o mesmo formato e a mesma notação curta das fontes do grafo (`codigo`, `doc`, `pesquisa`, `conversa`), com o mesmo cálculo de `hash` e `commit` para fontes locais e as mesmas proibições (arquivos `.env`, caminhos fora do workspace).

#### Scenario: Fonte de código com linhas
- **WHEN** o canvas é criado com `--fonte codigo:enginex-wallet:internal/withdraw/service.go:4-8`
- **THEN** a fonte gravada tem `hash` do bloco de linhas e o `commit` do repo

### Requirement: Detecção de desatualização
`kg canvas verificar` SHALL recalcular as fontes locais e as impressões dos nós vinculados de todos os canvases. Um canvas com fonte alterada ou removida, nó vinculado alterado ou nó removido MUST passar a `estado: desatualizado`, com a lista de divergências. Fontes movidas são relocalizadas, como no grafo. Uma atualização do canvas que reenvie `nos` ou `fontes` recalcula as impressões e volta o estado a `atual`.

#### Scenario: Nó vinculado mudou
- **WHEN** o resumo de um nó citado em `nos` é atualizado e `kg canvas verificar` roda
- **THEN** o canvas fica `desatualizado` com a divergência `nó alterado: <id>`

### Requirement: Comandos da CLI
A CLI SHALL oferecer `kg canvas criar` (`--de-json` arquivo ou `-`, `--id`, `--fonte`, `--no`, `--nota`, `--por`), `atualizar <id>` (`--revisao`, `--de-json` com o patch, `--nota`, `--por`), `mostrar <id>`, `listar` (`--no`, `--tag`), `buscar <termos>`, `remover <id>` (`--revisao`), `validar [<id>]` (valida um arquivo `--de-json` sem gravar, ou os canvases gravados) e `verificar`. Todos aceitam `--json`. A busca SHALL usar as mesmas regras de normalização da busca do grafo (sem acento, sem diferenciar maiúsculas) sobre título, descrição, tags e textos dos blocos.

#### Scenario: Validar sem gravar
- **WHEN** o agente roda `kg canvas validar --de-json rascunho.json --json`
- **THEN** recebe os erros ou os avisos, e nenhum arquivo é criado

#### Scenario: Remover exige a revisão
- **WHEN** `kg canvas remover fluxo-de-saque --revisao 2` roda e a revisão atual é 2
- **THEN** o arquivo do canvas é apagado

### Requirement: Comandos existentes preservados
Os comandos do grafo (`buscar`, `mostrar`, `vizinhos`, `adicionar-no`, `atualizar-no`, `ligar`, `revalidar`, `pendentes`, `verificar-fontes`, `manutencao`, `saude`, `validar`, `semear`, `servir`) MUST manter suas saídas e seus efeitos. A única adição é que `kg mostrar <no>` SHALL listar, ao final, os canvases que citam o nó, e o JSON de `mostrar` ganha o campo `canvases`.

#### Scenario: Grafo sem canvases
- **WHEN** o projeto não tem nenhum canvas
- **THEN** `kg mostrar <no>` produz a mesma saída de texto de antes
