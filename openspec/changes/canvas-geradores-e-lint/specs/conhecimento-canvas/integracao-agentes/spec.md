## ADDED Requirements

### Requirement: Geradores de blocos
O servidor MCP SHALL expor `canvas_gerar` (CLI `kg canvas gerar`), que recebe `gerador` e parâmetros e devolve uma lista de blocos DSL válidos, com ids únicos prefixados por `prefixo` (padrão: o nome do gerador), sem gravar nada. Os geradores MUST ser: `nos` (parâmetro `nos`: tabela com título, tipo, resumo e status, e o bloco `grafo` com esses nós), `relacoes` (`no`, `profundidade` até 2: diagrama com as arestas e suas descrições), `dados` (`colunas`, `linhas`, `unidade`, `grafico` em `barras` ou `linhas`: tabela e gráfico, recusando valores não numéricos nas séries), `linha-tempo-tarefa` (`tarefa`: linha do tempo com a criação e as revalidações dos itens da tarefa) e `modelo` (`canvas`: seções e blocos do canvas indicado com os mesmos ids e tipos, com textos substituídos por marcadores `[[preencher: ...]]` que descrevem o conteúdo original). Os itens gerados a partir do grafo MUST levar `procedencia: verificado` quando o item de origem tem fonte e está ativo, e `inferido` quando a relação é derivada ou o item está suspeito, vencido ou obsoleto; nesse caso a resposta traz um aviso de nível `gerador` com os itens. O gerador `modelo` mantém os ids do canvas de origem e não aceita `prefixo`. Limites (linhas, colunas, valores) MUST ser conferidos antes de montar os blocos, com o caminho do parâmetro. Parâmetros inválidos MUST resultar em erro com `codigo`, `caminho` e `dica`.

#### Scenario: Tabela e recorte dos nós de uma tarefa
- **WHEN** o agente chama `canvas_gerar` com `gerador: "nos"` e cinco ids
- **THEN** recebe um bloco `tabela` com as cinco linhas e um bloco `grafo` com os cinco nós, prontos para incluir no documento

#### Scenario: Documento irmão a partir de modelo
- **WHEN** o agente gera `modelo` de `change-benchmark-testes-wallet`
- **THEN** recebe as seções e blocos com a mesma estrutura e ids, com marcadores no lugar dos textos e dos números

#### Scenario: Dados não numéricos
- **WHEN** o gerador `dados` recebe uma linha com "312 s" numa coluna de série
- **THEN** a geração falha no caminho da célula com a dica de enviar o número e a unidade separados
