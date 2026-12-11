# conhecimento-canvas/documento Specification

## Purpose
Define a DSL JSON do canvas: o documento semântico que um agente escreve para explicar algo visualmente, validado de forma determinística antes de ser gravado ou exibido.

## Requirements

### Requirement: Documento semântico, sem código executável
Um canvas SHALL ser um objeto JSON com `versao` (inteiro, hoje `1`), `titulo` (obrigatório, até 200 caracteres), `descricao` (opcional, até 600), `tema` (`grafite`, `papel`, `forja`, `ultravioleta`, `acido`, `pergaminho`, `algodao-doce` ou `maresia`; padrão `grafite`), `blocos` (lista) e, opcionalmente, `secoes`, `nos`, `fontes` e `tags`. O documento MUST NOT aceitar campos de HTML, CSS, JavaScript, SVG livre ou coordenadas de tela; qualquer campo fora do contrato SHALL ser recusado. Os metadados operacionais (`id`, `revisao`, `criadoEm`, `atualizadoEm`, `criadoPor`, `atualizadoPor`, `historico`, `estado`) pertencem ao sistema e MUST ser recusados quando enviados pelo agente.

#### Scenario: Documento mínimo válido
- **WHEN** o agente envia `{"versao":1,"titulo":"Fluxo de saque","blocos":[{"id":"intro","tipo":"markdown","texto":"..."}]}`
- **THEN** o documento é aceito, com `tema` igual a `grafite`

#### Scenario: Campo desconhecido
- **WHEN** um bloco traz `"estilo": "color:red"`
- **THEN** a validação falha com código `DSL_ESQUEMA_INVALIDO`, caminho `blocos[0].estilo` e uma dica com os campos aceitos

#### Scenario: Metadado do sistema enviado pelo agente
- **WHEN** o documento enviado contém `"revisao": 7`
- **THEN** a validação falha com código `DSL_CAMPO_DO_SISTEMA` e caminho `revisao`

### Requirement: Erros acionáveis
Toda falha de validação MUST informar `codigo`, `mensagem`, `caminho` (no formato `blocos[2].itens[0].rotulo`) e `dica`. Os códigos são `DSL_ESQUEMA_INVALIDO`, `DSL_CAMPO_DO_SISTEMA`, `DSL_ID_DUPLICADO`, `DSL_REFERENCIA_INVALIDA`, `DSL_LIMITE_EXCEDIDO`, `DSL_VERSAO_NAO_SUPORTADA` e `DSL_SEGREDO`. A validação SHALL parar no primeiro erro, para que a correção seja pontual.

#### Scenario: Saída para agentes
- **WHEN** um comando de canvas falha na validação e foi chamado com `--json`
- **THEN** a saída de erro é um objeto JSON com `codigo`, `mensagem`, `caminho` e `dica`, e o código de saída é 1

### Requirement: Blocos de conteúdo
O sistema SHALL aceitar os tipos de bloco `markdown` (`texto`), `cabecalho` (`texto`, `nivel` 1–4), `destaque` (`titulo`, `subtitulo?`, `texto?`), `aviso` (`variante` em `info|sucesso|atencao|perigo`, `titulo?`, `texto`), `lista` (`itens` de texto, `ordenada?`), `checklist` (`itens` com `id` e `rotulo`, até 100), `tabela` (`colunas` e `linhas` com a mesma largura), `codigo` (`codigo`, `linguagem?`, `arquivo?`), `metrica` (`rotulo`, `valor`, `variacao?`, `contexto?`), `cartoes` (`itens` com `titulo`, `texto?`, `no?`), `etapas` (`itens` com `titulo`, `texto?`), `comparacao` (`colunas` com `titulo` e `itens`, de 2 a 4), `abas` (`abas` com `id`, `titulo` e `blocos`), `sanfona` (`itens` com `id`, `titulo` e `blocos`), `arvore` (`raiz` com `rotulo` e `filhos` recursivos) e `grade` (`blocos` filhos). Todo bloco MUST ter `id` (`[a-z0-9][a-z0-9_-]{0,63}`) e `tipo`, e pode ter `titulo`, `importancia` (`primaria|secundaria|apoio`), `composicao` (`auto|linha|grade|pilha|foco|dividida|assimetrica`), `densidade` (`compacta|confortavel|espacosa`) e `span` (inteiro de 1 a 4). Textos Markdown são exibidos sanitizados; código é texto inerte, nunca executado.

#### Scenario: Tipo desconhecido
- **WHEN** um bloco declara `"tipo": "video"`
- **THEN** a validação falha com `DSL_ESQUEMA_INVALIDO` no caminho `blocos[i].tipo` e a dica lista os tipos aceitos

#### Scenario: Tabela irregular
- **WHEN** uma linha da tabela tem mais células que `colunas`
- **THEN** a validação falha no caminho da linha com a largura esperada na dica

### Requirement: Recorte vivo do grafo
O bloco `grafo` SHALL referenciar nós do kg por `nos` (1 a 40 ids) e, opcionalmente, `profundidade` (0 a 2) e `relacoes` (tipos de relação). Ele não copia o conteúdo dos nós: o leitor resolve os nós e as arestas a partir do grafo atual. Os ids MUST existir no grafo do projeto no momento da gravação.

#### Scenario: Nó inexistente
- **WHEN** um bloco `grafo` cita `servico:nao-existe`
- **THEN** a gravação falha com `DSL_REFERENCIA_INVALIDA` e caminho `blocos[i].nos[j]`

### Requirement: Seções progressivas
O documento SHALL aceitar `secoes`, uma lista de 1 a 24 seções com `id`, `titulo`, `lead?`, `pergunta?` e `blocos`. Com `secoes`, `blocos` no topo é opcional e, se presente, aparece antes das seções. Um documento sem blocos em nenhum lugar MUST ser recusado.

#### Scenario: Documento vazio
- **WHEN** o documento não tem `blocos` nem `secoes` com blocos
- **THEN** a validação falha com `DSL_ESQUEMA_INVALIDO` e a dica pede ao menos um bloco

### Requirement: Identificadores únicos e referências locais
Os `id` de blocos MUST ser únicos em todo o documento, incluindo filhos de `grade`, `abas` e `sanfona` e blocos de seções. Os `id` de seções, abas, itens de sanfona e itens de checklist MUST ser únicos no seu escopo.

#### Scenario: Bloco filho duplicado
- **WHEN** um bloco dentro de uma aba tem o mesmo `id` de um bloco do topo
- **THEN** a validação falha com `DSL_ID_DUPLICADO` apontando o segundo bloco

### Requirement: Limites de segurança
O documento serializado MUST ter no máximo 512.000 bytes em UTF-8, profundidade de aninhamento até 16 níveis, até 200 blocos no total e até 64 itens por coleção, salvo limite próprio do tipo. Valores que não sejam JSON (NaN, infinito) MUST ser recusados. Excedido um limite, o erro usa `DSL_LIMITE_EXCEDIDO`.

#### Scenario: Documento grande demais
- **WHEN** o documento serializado passa de 512.000 bytes
- **THEN** a gravação falha com `DSL_LIMITE_EXCEDIDO` e nada é escrito em disco

### Requirement: Sem segredos
Os textos do canvas MUST passar pela mesma detecção de segredos do grafo. Um possível segredo recusa a gravação com `DSL_SEGREDO`, informando o caminho do campo sem exibir o valor.

#### Scenario: Token colado num bloco de código
- **WHEN** um bloco `codigo` contém um token GitHub `ghp_...`
- **THEN** a gravação falha com `DSL_SEGREDO`, caminho `blocos[i].codigo`, e o valor não aparece na mensagem

### Requirement: Inspeção de qualidade
Além da validação, o sistema SHALL sugerir revisão (avisos, sem bloquear a gravação) quando: uma coleção tem mais de 12 itens, há rótulos repetidos numa mesma coleção, um canvas não está ligado a nenhum nó do grafo, ou uma seção tem um único bloco que só repete o título.

#### Scenario: Rótulos repetidos
- **WHEN** um bloco `cartoes` tem dois itens com o mesmo título
- **THEN** a gravação acontece e a resposta inclui um aviso apontando o bloco
