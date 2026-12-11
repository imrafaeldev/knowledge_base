# grafo-conhecimento/visualizador-exploracao Specification

## Purpose
Torna o visualizador do grafo de conhecimento legível e explorável em grafos grandes. A capacidade cobre rótulos e arestas que comunicam significado, layout estável, modos de exploração (foco, agrupamento, busca contextual, impacto e caminho) e uma interface compacta, sem alterar os dados nem a natureza somente leitura e offline do visualizador.

## Requirements

### Requirement: Rótulos legíveis sem sobreposição excessiva
O visualizador SHALL decidir quais rótulos de nós exibir de acordo com o zoom e uma prioridade (nó selecionado, nó sob o cursor, resultados da busca ativa, vizinhos em foco e, depois, grau decrescente). Rótulos de menor prioridade que colidam com outro já exibido MUST ser ocultados. No zoom padrão (logo após ajustar o grafo à tela), nenhum par de rótulos visíveis MUST ter interseção maior que 20% da área do menor deles. Ao aproximar, os rótulos ocultos SHALL reaparecer à medida que o espaço permitir. Os rótulos longos são encurtados com reticências conforme a largura disponível, nunca no meio de uma palavra quando houver espaço para a palavra inteira.

#### Scenario: Zoom padrão sem colisões
- **WHEN** o visualizador termina de carregar o grafo do workspace e ajusta a visão à tela
- **THEN** nenhum par de rótulos visíveis se sobrepõe em mais de 20% da área do menor, e os nós de maior grau aparecem rotulados

#### Scenario: Aproximar revela rótulos
- **WHEN** o usuário aproxima o zoom sobre uma região densa
- **THEN** mais rótulos da região passam a ser exibidos, mantendo a regra de sobreposição

#### Scenario: Selecionado sempre rotulado
- **WHEN** o usuário seleciona um nó cujo rótulo estava oculto por colisão
- **THEN** o rótulo do nó selecionado é exibido, e os rótulos de menor prioridade que colidem com ele são ocultados

### Requirement: Título completo sob demanda
Ao passar o cursor sobre um nó, o visualizador SHALL exibir uma dica com o título completo, o tipo, o status e o `id`. Ao passar o cursor sobre uma aresta, SHALL exibir o tipo da relação, a direção (origem → destino, com títulos), a descrição, a proximidade e o status. A dica MUST desaparecer quando o cursor sai do elemento e MUST NOT alterar a seleção.

#### Scenario: Hover em nó com título truncado
- **WHEN** o usuário passa o cursor sobre um nó com título de 92 caracteres exibido com reticências
- **THEN** a dica mostra o título completo, o tipo, o status e o `id` do nó

#### Scenario: Hover em aresta
- **WHEN** o usuário passa o cursor sobre a aresta `servico:enginex-wallet` → `publica` → `evento:wallet-debited`
- **THEN** a dica mostra "publica", os títulos de origem e destino na ordem da direção, a descrição, a proximidade e o status

### Requirement: Modo foco
Ao selecionar um nó, o visualizador SHALL destacar o nó, seus vizinhos diretos e as arestas entre o nó e esses vizinhos, e SHALL atenuar todos os demais elementos. Vizinhos alcançados por arestas de saída e de entrada MUST ser visualmente distinguíveis entre si. O foco MUST ser aplicado sem mover nenhum nó e sem alterar o zoom, exceto quando a seleção pedir centralização (busca, painel ou navegação). Clicar no fundo do canvas ou pressionar Escape SHALL sair do foco.

#### Scenario: Conexões imediatas identificáveis
- **WHEN** o usuário clica em `servico:enginex-wallet`
- **THEN** o nó, seus vizinhos diretos e as arestas entre eles ficam destacados, os vizinhos de saída e de entrada têm marcações distintas, e o restante fica atenuado

#### Scenario: Foco não move o layout
- **WHEN** o usuário seleciona um nó clicando nele no canvas
- **THEN** as posições de todos os nós e o zoom permanecem idênticos aos de antes do clique

#### Scenario: Sair do foco
- **WHEN** há um nó em foco e o usuário pressiona Escape
- **THEN** a seleção é limpa, nenhum elemento fica atenuado e o parâmetro `sel` some da URL

### Requirement: Arestas semânticas
Cada tipo de relação SHALL pertencer a uma categoria semântica (dependência, produção, estrutura, conhecimento ou contextual). A categoria define a cor da linha e a forma da ponta da seta. A direção MUST ser identificável por uma ponta de seta no destino em todas as arestas exibidas. O status da aresta MUST continuar representado pelo estilo da linha (contínua para `ativo`, tracejada para `vencido` e `suspeito`, pontilhada para `obsoleto`), e a proximidade, pela espessura. Arestas destacadas, e as arestas no viewport quando o zoom está alto, SHALL exibir o tipo da relação como rótulo.

#### Scenario: Tipos distinguíveis sem seleção
- **WHEN** o grafo exibe uma aresta `depende-de` e uma `documentado-em`, ambas ativas
- **THEN** as duas têm cor e forma de seta diferentes, e a legenda explica cada uma

#### Scenario: Status e tipo combinados
- **WHEN** uma aresta `chama` está `suspeito`
- **THEN** ela mantém a cor e a seta da categoria dependência e usa linha tracejada

#### Scenario: Direção preservada
- **WHEN** existe a aresta A → `consome` → B
- **THEN** a ponta da seta é desenhada junto de B, nunca junto de A

### Requirement: Layout estável e determinístico
Para os mesmos dados, os mesmos filtros e o mesmo agrupamento, o layout inicial SHALL produzir as mesmas posições em carregamentos diferentes. Interações locais (seleção, hover, foco, busca, impacto, caminho, abrir ou recolher painéis e mudar o zoom) MUST NOT mover nós já posicionados. Ao mudar filtros, os nós que continuam visíveis MUST manter suas posições, e os nós que passam a aparecer SHALL ser posicionados perto de vizinhos já posicionados, sem sobrepor nós existentes. Posições ajustadas pelo usuário (arrastando) MUST ser preservadas até que ele acione "Reorganizar", que é a única ação que recalcula o layout completo. O layout completo SHALL espaçar os nós de forma que nenhum par de nós visíveis se sobreponha.

#### Scenario: Recarregar produz o mesmo desenho
- **WHEN** o usuário recarrega a página com a mesma URL e os mesmos dados
- **THEN** cada nó aparece na mesma posição do carregamento anterior

#### Scenario: Filtro preserva posições
- **WHEN** o usuário desmarca o tipo `pesquisa` e depois o marca de novo
- **THEN** os nós que nunca saíram da visão não mudam de posição, e os nós de `pesquisa` voltam às posições que tinham

#### Scenario: Arrastar persiste
- **WHEN** o usuário arrasta um nó e depois muda um filtro que mantém esse nó visível
- **THEN** o nó continua na posição em que foi solto

### Requirement: Distribuição de nós altamente conectados
Um nó SHALL ser considerado hub quando seu grau entre os elementos visíveis for maior ou igual a um limiar configurável (padrão 12). Os vizinhos-folha de um hub (nós visíveis cuja única aresta visível liga ao hub) SHALL ser dispostos ao redor dele, sem sobreposição. O usuário SHALL poder recolher os vizinhos-folha de um hub, que passam a ser representados por um indicador "+N" no hub, e expandi-los de volta. Recolher ou expandir MUST NOT mover nós que não sejam esses vizinhos-folha. Hubs com mais de 30 vizinhos-folha SHALL começar recolhidos.

#### Scenario: Recolher vizinhança do hub
- **WHEN** o usuário recolhe a vizinhança de `conceito:plataforma-enginex`
- **THEN** os vizinhos-folha desse hub deixam de ser exibidos, o hub mostra "+N" com a quantidade ocultada, e os demais nós não se movem

#### Scenario: Expandir vizinhança
- **WHEN** o usuário expande um hub recolhido
- **THEN** os vizinhos-folha reaparecem ao redor do hub, nas posições que tinham antes de serem recolhidos (ou em anel, se nunca foram posicionados)

#### Scenario: Busca alcança folha recolhida
- **WHEN** o usuário seleciona, pela busca, um nó que está recolhido em um hub
- **THEN** a vizinhança do hub é expandida, e o nó é selecionado e centralizado

### Requirement: Agrupamento semântico
O visualizador SHALL oferecer os modos de agrupamento `nenhum` (padrão), `repo`, `tipo`, `tag` e `comunidade`. Cada nó visível pertence a exatamente um grupo: em `repo`, ao repo mais citado nas suas fontes (empate em ordem alfabética, e `workspace` quando não houver repo); em `tipo`, ao seu tipo; em `tag`, à sua tag mais frequente no grafo (empate em ordem alfabética, e `sem-tag` quando não houver tag); em `comunidade`, à comunidade calculada de forma determinística a partir da estrutura das arestas visíveis. Os grupos SHALL ser exibidos como regiões rotuladas com contagem de nós e SHALL poder ser recolhidos em um único elemento ou expandidos individualmente.

#### Scenario: Agrupar por repo
- **WHEN** o usuário escolhe o agrupamento `repo`
- **THEN** cada nó aparece dentro da região do seu repo principal, e cada região mostra o nome do repo e a contagem de nós

#### Scenario: Recolher grupo
- **WHEN** o usuário recolhe o grupo `enginex-wallet`
- **THEN** os nós do grupo são substituídos por um único elemento com o nome e a contagem, e as arestas reais entre esse grupo e o resto aparecem agregadas, com a quantidade e os tipos de relação

#### Scenario: Comunidades determinísticas
- **WHEN** o usuário escolhe `comunidade` duas vezes, com os mesmos dados e filtros
- **THEN** a atribuição de nós a comunidades é idêntica nas duas vezes

### Requirement: Agrupamentos não alteram os dados
Agrupar, recolher grupos ou hubs e agregar arestas MUST NOT modificar os nós e as arestas carregados de `knowledge/graph.json`, nem criar relações entre nós. Uma aresta agregada SHALL representar apenas arestas reais existentes, preservando a direção (A→B e B→A são agregadas separadamente). Ao ser inspecionada, ela SHALL listar as arestas reais que representa. Elementos sintéticos (grupos e arestas agregadas) MUST NOT aparecer nos resultados da busca, na análise de impacto nem na exploração de caminhos, que operam somente sobre os dados reais.

#### Scenario: Dados intactos após agrupar
- **WHEN** o usuário agrupa por `comunidade`, recolhe todos os grupos e depois volta para `nenhum`
- **THEN** os nós e as arestas em memória são idênticos aos carregados, e a visão volta a exibir as mesmas arestas reais de antes

#### Scenario: Inspecionar aresta agregada
- **WHEN** o usuário clica em uma aresta agregada entre dois grupos recolhidos
- **THEN** o painel lista cada aresta real representada, com origem, tipo, destino e descrição, e cada uma é navegável

#### Scenario: Sem relação inventada
- **WHEN** dois grupos não têm nenhuma aresta real entre os seus nós
- **THEN** nenhuma aresta agregada é desenhada entre eles

### Requirement: Busca contextual
A busca SHALL manter as regras e a ordenação da busca da CLI. Enquanto houver uma consulta, o visualizador SHALL destacar no grafo todos os nós encontrados que estão visíveis e mostrar um contador ("i de N"). Enter e Shift+Enter SHALL navegar para o próximo e para o anterior resultado, centralizando e selecionando cada um. As setas SHALL percorrer a lista de resultados. Os resultados ocultos pelos filtros, pelo limite de renderização, por um hub recolhido ou por um grupo recolhido SHALL ser marcados como tal na lista e, ao serem escolhidos, trazidos à visão. Escape SHALL fechar a lista e remover o destaque da busca.

#### Scenario: Destacar e navegar
- **WHEN** o usuário digita `wallet` e pressiona Enter duas vezes
- **THEN** todas as ocorrências visíveis ficam destacadas, o segundo resultado é centralizado e selecionado, e o contador mostra "2 de N"

#### Scenario: Resultado oculto pelos filtros
- **WHEN** o tipo `evento` está desmarcado e o usuário busca `wallet debited`
- **THEN** o resultado aparece marcado como oculto pelos filtros, e escolhê-lo exibe o nó, o seleciona e o centraliza, sem alterar os filtros

#### Scenario: Paridade preservada
- **WHEN** as consultas da fixture compartilhada são executadas no visualizador
- **THEN** os resultados e a ordem são idênticos aos esperados pela CLI

### Requirement: Painel de detalhes ampliado
Além do conteúdo atual (título, tipo, resumo, detalhes em Markdown, tags, fontes, ciclo de vida e comando de revalidação), o painel de um nó SHALL agrupar as relações de entrada e de saída por tipo de relação, com a contagem de cada grupo. SHALL também listar até 10 entidades relacionadas a dois saltos (excluindo os vizinhos diretos), indicando por qual vizinho cada uma é alcançada. E SHALL oferecer as ações "Focar", "Impacto", "Dependências", "Caminho a partir daqui" e "Copiar id". As seções do painel SHALL ser recolhíveis, e esse estado SHALL ser lembrado entre seleções. O painel de uma aresta SHALL mostrar a categoria semântica e a direção em texto ("origem → tipo → destino").

#### Scenario: Relações agrupadas
- **WHEN** o usuário seleciona `servico:enginex-wallet`
- **THEN** o painel mostra as relações de saída e de entrada agrupadas por tipo, com contagens, incluindo as obsoletas com selo

#### Scenario: Entidades a dois saltos
- **WHEN** o usuário seleciona um nó cujos vizinhos têm outros vizinhos
- **THEN** o painel lista até 10 entidades a dois saltos, com o vizinho intermediário, e clicar em uma delas a seleciona e centraliza

#### Scenario: Seção recolhida persiste
- **WHEN** o usuário recolhe a seção "Ciclo de vida" e seleciona outro nó
- **THEN** a seção "Ciclo de vida" continua recolhida no novo nó

### Requirement: Análise de impacto
A partir de um nó, o visualizador SHALL calcular, sobre todos os dados reais (excluindo itens `obsoleto`, salvo quando o filtro de status os incluir), dois sentidos de travessia. Em "impactados", são os nós afetados por uma mudança no nó. Em "dependências", são os nós de que ele depende. Cada tipo de relação tem um sentido de propagação de impacto padrão: de destino para origem, de origem para destino, nos dois sentidos ou nenhum. Os tipos `relacionado-a` e `substitui` ficam fora por padrão, e o usuário SHALL poder incluir ou excluir tipos. A profundidade máxima é configurável de 1 a 6 (padrão 3). O resultado MUST diferenciar visualmente e na lista os nós diretos (profundidade 1) dos transitivos (profundidade 2 ou mais), informar a profundidade mínima de cada nó e um caminho que justifica a inclusão, tratar ciclos sem repetir nós e avisar quando a profundidade máxima truncar a travessia. Os nós do resultado ocultos pelos filtros SHALL ser trazidos à visão e marcados como tal.

#### Scenario: Diretos e transitivos
- **WHEN** existem A → `depende-de` → B e C → `chama` → A, e o usuário pede "impactados" de B
- **THEN** A aparece como impacto direto (profundidade 1), C aparece como impacto transitivo (profundidade 2) com o caminho C → A → B, e os dois têm estilos distintos

#### Scenario: Sentido inverso
- **WHEN** o usuário pede "dependências" de C no mesmo grafo
- **THEN** A aparece como dependência direta e B como dependência transitiva

#### Scenario: Relações contextuais excluídas por padrão
- **WHEN** B só se liga a D por `relacionado-a` e o usuário pede "impactados" de B sem alterar os tipos
- **THEN** D não aparece no resultado, e incluir `relacionado-a` faz D aparecer

#### Scenario: Ciclo e truncamento
- **WHEN** o grafo tem um ciclo de dependência maior que a profundidade máxima escolhida
- **THEN** a travessia termina sem repetir nós e mostra o aviso de truncamento por profundidade

### Requirement: Exploração de caminhos
O usuário SHALL poder escolher duas entidades (origem e destino) e ver o caminho mais curto entre elas sobre os dados reais. O visualizador SHALL procurar primeiro um caminho que respeite a direção das arestas. Se não houver, SHALL procurar um caminho que ignore a direção e marcar cada aresta percorrida no sentido contrário. Havendo empate no número de saltos, SHALL escolher o caminho de maior proximidade somada e, persistindo o empate, a ordem lexicográfica dos ids. O caminho SHALL ser destacado no grafo (os nós ocultos pelos filtros são trazidos à visão), com o restante atenuado, e listado passo a passo no painel com o tipo e a direção de cada relação. Quando não houver caminho, o visualizador SHALL informar isso de forma explícita.

#### Scenario: Caminho direcionado
- **WHEN** o usuário escolhe origem `servico:enginex-wallet` e destino `evento:wallet-debited`
- **THEN** o caminho é destacado e listado como `enginex-wallet` → `publica` → `wallet.debited`

#### Scenario: Somente caminho não direcionado
- **WHEN** só existe ligação entre X e Y percorrendo uma aresta no sentido contrário
- **THEN** o caminho é exibido, a aresta invertida é marcada como "percorrida no sentido contrário", e o painel informa que não há caminho direcionado

#### Scenario: Sem caminho
- **WHEN** origem e destino estão em componentes desconectados
- **THEN** o painel informa que não existe caminho entre as entidades, e nenhum elemento fica destacado como caminho

### Requirement: Sidebar compacta com contagens
Cada seção de filtro SHALL poder ser recolhida e expandida, e o estado SHALL ser lembrado no navegador. Cada valor de filtro (status, tipo, relação, tag e repo) SHALL exibir a quantidade de itens que estariam visíveis com aquele valor, considerando os demais filtros ativos. Os valores com contagem zero ficam visualmente atenuados. Os grupos de opções SHALL ter as ações "todos" e "nenhum", e as listas de tags e repos SHALL ter um campo para filtrar as opções por texto.

#### Scenario: Contagem facetada
- **WHEN** o filtro de repo `enginex-wallet` está ativo
- **THEN** a contagem de cada tipo de nó reflete apenas os nós que também atendem ao filtro de repo

#### Scenario: Nenhum e todos
- **WHEN** o usuário clica em "nenhum" na seção de tipo de relação e depois em "todos"
- **THEN** primeiro nenhuma aresta é exibida, e depois todas as arestas que atendem aos demais filtros voltam, com a URL refletindo cada estado

### Requirement: Filtros ativos visíveis e limpeza rápida
O visualizador SHALL exibir, acima do canvas, uma faixa com um chip para cada filtro fora do padrão, com rótulo legível (por exemplo, "status: vencido, suspeito"). Remover um chip SHALL restaurar o padrão daquele filtro, e "Limpar tudo" SHALL restaurar todos os filtros ao padrão, preservando `agora`, o agrupamento e a posição dos nós. Os filtros MUST continuar combináveis entre si (E entre categorias, OU dentro de cada categoria), como hoje.

#### Scenario: Remover um filtro pelo chip
- **WHEN** os filtros `tipos=regra-negocio` e `status=vencido,suspeito` estão ativos e o usuário remove o chip de tipo
- **THEN** apenas o filtro de status continua ativo, o grafo é atualizado e a URL deixa de conter `tipos`

#### Scenario: Limpar tudo
- **WHEN** há cinco filtros ativos e o usuário aciona "Limpar tudo"
- **THEN** nenhum chip permanece, a URL só mantém `agora` (se havia) e os parâmetros de exploração, e os nós que continuam visíveis não mudam de posição

### Requirement: Legenda dinâmica
A legenda SHALL listar apenas os tipos de nó e as categorias de relação presentes na visão atual, com a contagem de cada um, além do código de status (borda dos nós e linha das arestas) e de nível de consolidação. SHALL incluir os estados de interação que estiverem ativos (selecionado, vizinho de saída, vizinho de entrada, atenuado, resultado da busca, impacto direto, impacto transitivo e caminho), com o mesmo estilo usado no grafo. A legenda SHALL ser atualizada quando filtros, agrupamento ou modo de exploração mudarem.

#### Scenario: Legenda reflete a visão
- **WHEN** o usuário filtra apenas o tipo `servico`
- **THEN** a legenda de tipos mostra só `servico`, com a contagem de nós visíveis

#### Scenario: Estados do modo impacto
- **WHEN** a análise de impacto está ativa
- **THEN** a legenda mostra as entradas "impacto direto" e "impacto transitivo" com os estilos usados no grafo

### Requirement: Painéis recolhíveis e redimensionáveis
A sidebar de filtros e o painel de detalhes SHALL poder ser recolhidos e expandidos (por botão e por atalho de teclado) e redimensionados arrastando a borda, dentro de larguras mínima e máxima. As larguras e o estado de cada painel SHALL ser lembrados no navegador. Ao mudar o tamanho dos painéis, o canvas SHALL ocupar o espaço disponível, mantendo o centro da visão, sem mover nós e sem recalcular o layout. Sem armazenamento disponível no navegador, os painéis SHALL usar os valores padrão e continuar funcionando.

#### Scenario: Recolher a sidebar
- **WHEN** o usuário recolhe a sidebar de filtros
- **THEN** o canvas se alarga, o ponto central da visão continua no centro do canvas e nenhum nó muda de posição no grafo

#### Scenario: Preferência lembrada
- **WHEN** o usuário redimensiona o painel de detalhes e recarrega a página
- **THEN** o painel volta com a largura escolhida

### Requirement: Controles de navegação
O visualizador SHALL oferecer controles visíveis, com atalhos de teclado equivalentes, para aproximar, afastar, ajustar todo o grafo visível à tela, centralizar na seleção atual e redefinir a visão. Redefinir a visão encerra o foco, a busca, o impacto e o caminho e ajusta à tela, mas mantém os filtros, o agrupamento e as posições dos nós. Os atalhos MUST NOT disparar enquanto o foco do teclado estiver em um campo de texto. Os controles SHALL ser operáveis só pelo teclado e ter nomes acessíveis.

#### Scenario: Ajustar à tela
- **WHEN** o usuário aciona "ajustar à tela"
- **THEN** todos os nós visíveis ficam dentro do canvas, com margem, e as posições no grafo não mudam

#### Scenario: Redefinir a visão
- **WHEN** a análise de impacto está ativa com filtros aplicados e o usuário aciona "redefinir a visão"
- **THEN** o impacto e a seleção são encerrados, os filtros continuam aplicados e o grafo é ajustado à tela

#### Scenario: Atalho não interfere na busca
- **WHEN** o usuário digita `+` no campo de busca
- **THEN** o caractere é inserido na busca e o zoom não muda

### Requirement: Estado de exploração consistente e compartilhável
A seleção, os filtros, o agrupamento, os grupos e hubs recolhidos e o modo de exploração ativo (foco, impacto com sentido, profundidade e tipos, ou caminho com origem e destino) SHALL ser refletidos na URL, e abrir essa URL SHALL restaurar o mesmo estado. Os parâmetros existentes (`status`, `tipos`, `rel`, `tags`, `repos`, `nivelMin`, `nivelMax`, `prox`, `vence`, `limite`, `sel` e `agora`) MUST manter o significado atual, e URLs antigas MUST continuar funcionando. Os valores inválidos ou que referenciem ids inexistentes SHALL ser ignorados, com o padrão no lugar e sem erro. O zoom e o enquadramento MUST permanecer estáveis quando filtros, seleção ou modos mudam, salvo quando a ação pedir centralização ou ajuste explicitamente.

#### Scenario: Compartilhar uma análise de impacto
- **WHEN** o usuário abre em outra aba a URL de uma análise de impacto com profundidade 2 e agrupamento `repo`
- **THEN** a nova aba mostra a mesma análise, a mesma profundidade e o mesmo agrupamento

#### Scenario: URL antiga
- **WHEN** o usuário abre uma URL gerada antes desta mudança, com `status`, `tipos` e `sel`
- **THEN** os filtros e a seleção são aplicados exatamente como antes

#### Scenario: Parâmetro inválido
- **WHEN** a URL contém `grupo=inexistente` e `caminho` com um id que não existe
- **THEN** o visualizador carrega sem agrupamento e sem caminho, sem erros no console

### Requirement: Desempenho em grafos maiores
Com um grafo de 3.000 nós e 10.000 arestas e o limite padrão de renderização, as interações locais (selecionar, focar, hover e destacar a busca) MUST responder em até 250 ms sem recriar os elementos do grafo. Mudar filtros MUST responder em até 1,5 s, atualizando só os elementos que entram e saem. Calcular o impacto (profundidade 3) ou um caminho MUST levar no máximo 500 ms. Com 10.000 nós e 30.000 arestas, o visualizador MUST carregar em até 20 s e continuar operável (busca, filtros, foco e impacto) dentro do limite de renderização. O cálculo de rótulos MUST NOT bloquear o pan e o zoom: ele é feito quando a visão para de se mover.

#### Scenario: Seleção sem recriação
- **WHEN** o usuário seleciona um nó no grafo de 3.000 nós
- **THEN** a seleção e o foco são aplicados em até 250 ms, e os elementos existentes no canvas continuam os mesmos objetos (nenhum é removido nem readicionado)

#### Scenario: Grafo de 10.000 nós
- **WHEN** o visualizador abre um grafo de 10.000 nós e 30.000 arestas sem filtros
- **THEN** a página fica pronta em até 20 s, com o aviso de limite de renderização, e o impacto de um nó com profundidade 3 é calculado em até 500 ms

### Requirement: Preservação das garantias do visualizador
Todas as funcionalidades desta capacidade MUST funcionar offline, sem requisições a hosts externos e sem etapa de build. MUST manter o visualizador somente leitura: nenhuma interação grava em `knowledge/graph.json` nem chama métodos de escrita do servidor. Conteúdo vindo do grafo e exibido em dicas, chips, legenda ou painel MUST ser escapado ou sanitizado, como já acontece no painel atual.

#### Scenario: Sem rede externa nem escrita
- **WHEN** o usuário usa foco, agrupamento, impacto, caminho e busca em sequência
- **THEN** nenhuma requisição a host externo nem requisição diferente de GET é feita, e `knowledge/graph.json` continua inalterado

#### Scenario: Título malicioso na dica
- **WHEN** um nó tem título contendo `<img src=x onerror=alert(1)>`
- **THEN** a dica e o painel exibem o texto literalmente, sem executar script
