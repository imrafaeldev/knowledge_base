# grafo-conhecimento/modelo Specification

## Purpose
Define o formato JSON navegável do grafo de conhecimento do workspace EngineX e as operações para consultar, navegar e alimentar esse grafo com segurança, preservando a integridade e a rastreabilidade de cada informação.

## Requirements

### Requirement: Arquivo único e canônico do grafo
O grafo SHALL ser persistido em `knowledge/graph.json`, na raiz do workspace, como um único documento JSON com os campos `versaoEsquema`, `geradoEm`, `nos` e `arestas`. O arquivo MUST ser serializado de forma determinística (chaves ordenadas, nós e arestas ordenados por `id`, indentação fixa e um item por bloco), para que diffs e merges no git fiquem legíveis.

#### Scenario: Serialização estável
- **WHEN** o grafo é carregado e salvo de novo sem nenhuma alteração
- **THEN** o conteúdo de `knowledge/graph.json` fica byte a byte idêntico ao original

#### Scenario: Grafo inexistente
- **WHEN** uma operação de leitura é executada e `knowledge/graph.json` não existe
- **THEN** a operação trata o grafo como vazio e informa que nenhum conhecimento foi registrado ainda

### Requirement: Estrutura de nó
Cada nó MUST ter `id` único no formato `<tipo>:<slug-kebab-case>`, `tipo`, `titulo`, `resumo` (até 280 caracteres), `detalhes` (Markdown, opcional), `tags` (lista), `fontes` (lista, ao menos uma) e o bloco `ciclo` de metadados de ciclo de vida. O `tipo` MUST pertencer ao vocabulário definido em `knowledge/schema.json`. O vocabulário inicial é: `servico`, `modulo`, `arquivo`, `conceito`, `regra-negocio`, `fluxo`, `endpoint`, `evento`, `tabela`, `decisao`, `pesquisa`, `runbook`.

#### Scenario: Nó válido aceito
- **WHEN** um agente adiciona um nó `regra-negocio:saque-exige-kyc-aprovado` com título, resumo e uma fonte
- **THEN** o nó é gravado com o bloco `ciclo` inicializado, e a operação retorna o `id`

#### Scenario: Tipo desconhecido rejeitado
- **WHEN** um agente tenta adicionar um nó com `tipo` fora do vocabulário
- **THEN** a operação falha sem alterar o grafo e lista os tipos válidos

#### Scenario: Id duplicado
- **WHEN** um agente tenta adicionar um nó cujo `id` já existe
- **THEN** a operação falha e indica que o nó deve ser atualizado em vez de recriado

### Requirement: Estrutura de aresta com descrição obrigatória
Cada aresta MUST ter `id` determinístico (`<origem>|<tipo>|<destino>`), `origem`, `destino`, `tipo`, `descricao` não vazia, `proximidade` (número entre 0 e 1, em que 1 é o mais próximo), `fontes` e o bloco `ciclo`. O `tipo` MUST pertencer ao vocabulário de relações em `knowledge/schema.json`. O vocabulário inicial é: `depende-de`, `chama`, `publica`, `consome`, `persiste-em`, `implementa`, `aplica-regra`, `documentado-em`, `parte-de`, `expoe`, `decidido-por`, `substitui`, `relacionado-a`.

#### Scenario: Aresta sem descrição rejeitada
- **WHEN** um agente tenta criar uma aresta sem `descricao` ou com descrição vazia
- **THEN** a operação falha sem alterar o grafo

#### Scenario: Aresta para nó inexistente rejeitada
- **WHEN** a `origem` ou o `destino` de uma aresta não existe no grafo
- **THEN** a operação falha e informa qual extremidade está ausente

#### Scenario: Proximidade padrão
- **WHEN** uma aresta é criada sem `proximidade`
- **THEN** ela recebe o valor padrão 0.5

### Requirement: Fontes rastreáveis
Cada fonte MUST ter um `tipo`: `codigo`, `doc`, `pesquisa` ou `conversa`. Uma fonte `codigo` MUST conter `repo` (nome do diretório em `enginex-projects/` ou `workspace`), `caminho` relativo ao repo e, opcionalmente, `linhas` e `commit`. Uma fonte `doc` MUST conter `caminho` ou `url`. Ao registrar uma fonte `codigo` ou `doc` local, o sistema MUST calcular e gravar `hash` (SHA-256 do conteúdo referenciado), para detectar mudanças depois.

#### Scenario: Hash registrado para fonte de código
- **WHEN** um nó é adicionado com fonte `{tipo: codigo, repo: enginex-wallet, caminho: internal/withdraw/service.go}`
- **THEN** a fonte é gravada com o `hash` do arquivo atual e o `commit` HEAD do repo, se ele for um repositório git

#### Scenario: Fonte local inexistente
- **WHEN** a fonte aponta para um arquivo que não existe
- **THEN** a operação falha e indica o caminho resolvido que não foi encontrado

### Requirement: Proibição de segredos
O sistema MUST rejeitar qualquer escrita cujos campos textuais contenham padrões de segredo conhecidos (chaves privadas, tokens de provedores, atribuições `senha=`/`password=`/`secret=`/`token=` com valor literal, ou conteúdo copiado de arquivos `.env`). Também MUST rejeitar fontes que apontem para arquivos `.env` que não sejam `*.example`.

#### Scenario: Token em detalhes
- **WHEN** um agente tenta gravar um nó cujo `detalhes` contém `ghp_` seguido de um token
- **THEN** a operação falha, o grafo não é alterado e a mensagem indica o campo afetado, sem ecoar o valor

### Requirement: Busca textual
O sistema SHALL oferecer busca por termos sobre `id`, `titulo`, `resumo`, `detalhes`, `tags` e `descricao` das arestas, sem diferenciar maiúsculas de minúsculas nem acentos. A busca SHALL retornar os resultados ordenados por relevância e aceitar filtros por `tipo`, `tag`, `repo` e `status`. Por padrão, a busca MUST excluir nós com status `obsoleto`.

#### Scenario: Busca sem acento encontra termo acentuado
- **WHEN** o agente busca `saque kyc`
- **THEN** o nó `regra-negocio:saque-exige-kyc-aprovado` aparece entre os resultados, com seu status de ciclo de vida

#### Scenario: Saída para agentes
- **WHEN** a busca é executada com saída JSON
- **THEN** cada resultado traz `id`, `tipo`, `titulo`, `resumo`, `status` e `vencido` (booleano)

### Requirement: Navegação por vizinhança
O sistema SHALL retornar a vizinhança de um nó até uma profundidade configurável (padrão 1, máximo 3). A navegação SHALL incluir o tipo, a descrição e a proximidade de cada aresta percorrida, e aceitar filtro por tipo de relação e proximidade mínima.

#### Scenario: Vizinhos de um serviço
- **WHEN** o agente pede os vizinhos de `servico:enginex-wallet` com profundidade 1
- **THEN** recebe cada nó adjacente junto da aresta que o liga, com `descricao` e `proximidade`, ordenado por proximidade decrescente

### Requirement: Atualização e mesclagem
O sistema SHALL permitir atualizar campos de nós e arestas existentes e acrescentar fontes e tags sem duplicá-las. Toda atualização de conteúdo MUST ser tratada como uma revalidação com resultado `alterado` (ver `grafo-conhecimento/ciclo-de-vida`).

#### Scenario: Acrescentar fonte
- **WHEN** um agente adiciona uma fonte já existente (mesmo repo e caminho) a um nó
- **THEN** a fonte não é duplicada, e o `hash` dela é atualizado

### Requirement: Validação de integridade
O sistema SHALL oferecer uma validação completa do grafo, que verifica o esquema, a unicidade de ids, as arestas órfãs, os vocabulários, a ausência de segredos e a coerência do bloco `ciclo`. A validação MUST terminar com código de saída diferente de zero quando houver erro.

#### Scenario: Grafo editado à mão com aresta órfã
- **WHEN** a validação roda sobre um grafo com aresta apontando para um nó removido
- **THEN** o comando lista a aresta e o nó ausente e termina com código de saída 1

### Requirement: Escrita atômica
Toda escrita no grafo MUST ser atômica (arquivo temporário seguido de renomeação) e protegida contra escritas concorrentes, para que dois agentes rodando ao mesmo tempo não corrompam o arquivo.

#### Scenario: Duas escritas simultâneas
- **WHEN** dois processos adicionam nós diferentes ao mesmo tempo
- **THEN** ambos os nós estão presentes no arquivo final, e o JSON é válido
