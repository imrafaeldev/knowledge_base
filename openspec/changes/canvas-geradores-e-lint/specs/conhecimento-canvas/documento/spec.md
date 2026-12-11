## ADDED Requirements

### Requirement: Marcadores pendentes
Um texto de qualquer campo do documento que contenha um marcador `[[preencher: <descrição>]]` (exceto em blocos `codigo` e `codigo-anotado`, que podem documentar a DSL) MUST fazer a gravação falhar com `DSL_MARCADOR_PENDENTE`, listando o caminho de cada marcador e a descrição dele na dica. `canvas_validar` MUST relatar os marcadores como erros, sem gravar.

#### Scenario: Canvas criado a partir de modelo e não preenchido
- **WHEN** um agente grava um canvas gerado pelo modelo de `change-benchmark-testes-wallet` sem substituir dois marcadores
- **THEN** a gravação falha com `DSL_MARCADOR_PENDENTE` e os dois caminhos

### Requirement: Inspeção editorial
Além da inspeção de qualidade estrutural, o sistema SHALL emitir avisos com `nivel: "editorial"` (sem bloquear a gravação) quando: um item ou bloco tem `procedencia: verificado` e o canvas não tem fontes nem nós citados que o sustentem (o `no` de alvos do roteiro, que é id de diagrama, não conta); o texto usa datas relativas (como "ontem", "semana passada", "recentemente", "yesterday", "last week"; "hoje" e "today" não contam, pois significam "atualmente", e código inline ou em bloco é ignorado); um termo de `semantica.termos` não aparece em nenhum texto do documento; uma seção não cita nenhum nó, fonte ou recorte do grafo num documento com mais de uma seção (menciona uma fonte do topo pelo nome do arquivo ou um nó de `nos` por id, slug ou título, também a ancora); um bloco `metrica` não tem unidade no valor nem `contexto`; ou um link interno aponta para canvas, seção ou nó inexistente. Cada aviso MUST trazer `caminho`, `mensagem` e `dica`. Com `estrito: true` em `canvas_validar`, os avisos editoriais MUST ser devolvidos como erros e o documento considerado inválido.

#### Scenario: Data relativa
- **WHEN** um bloco diz "o teste passou a falhar ontem"
- **THEN** a gravação acontece com um aviso editorial no caminho do bloco e a dica de usar a data

#### Scenario: Verificado sem sustentação
- **WHEN** um bloco `sequencia` marca uma mensagem como `verificado` e o canvas não tem `fontes` nem `nos`
- **THEN** a resposta traz um aviso editorial no caminho do item

#### Scenario: Modo estrito antes de entregar
- **WHEN** o agente valida com `estrito: true` um documento com um termo de leitura ausente do texto
- **THEN** a validação falha e indica o termo

#### Scenario: Seção ancorada por menção
- **WHEN** uma seção intitulada `proposal` não tem bloco com nó e o canvas tem a fonte `.../proposal.md` no topo
- **THEN** não há aviso de seção sem âncora para ela

#### Scenario: Marcador em bloco de código
- **WHEN** um bloco `codigo` contém `[[preencher: x]]` como exemplo da DSL
- **THEN** a gravação não é recusada por causa dele
