## MODIFIED Requirements

### Requirement: Arestas semânticas
Cada tipo de relação SHALL pertencer a uma categoria semântica (dependência, produção, estrutura, conhecimento ou contextual). A categoria define a forma da ponta da seta e a cor da linha. A direção MUST ser identificável por uma ponta de seta no destino em todas as arestas exibidas. Em repouso, as arestas SHALL ser desenhadas finas, numa cor neutra única e translúcidas, para que a estrutura do grafo não seja encoberta. A cor da categoria, a espessura plena pela proximidade e o estilo de status da linha (contínua para `ativo`, tracejada para `vencido` e `suspeito`) SHALL aparecer nas arestas destacadas: as do nó sob o ponteiro, da vizinhança em foco, a aresta selecionada e as de caminho e impacto. Arestas `obsoleto` SHALL ser pontilhadas sempre. Com um foco ativo, as arestas atenuadas SHALL ficar quase invisíveis. Arestas destacadas, e as arestas no viewport quando o zoom está alto, SHALL exibir o tipo da relação como rótulo.

#### Scenario: Grafo em repouso sem ruído
- **WHEN** o grafo é aberto sem seleção
- **THEN** todas as arestas usam a mesma cor neutra, e a legenda explica que a cor da categoria aparece ao destacar

#### Scenario: Tipos distinguíveis sem seleção
- **WHEN** o grafo exibe uma aresta `depende-de` e uma `documentado-em`, ambas ativas, sem seleção
- **THEN** as duas têm forma de seta diferente, e a legenda explica cada uma

#### Scenario: Cor da categoria ao destacar
- **WHEN** essas duas arestas são destacadas
- **THEN** as duas passam a ter cores diferentes, as da sua categoria

#### Scenario: Status e tipo combinados
- **WHEN** uma aresta `chama` está `suspeito` e é destacada
- **THEN** ela usa a cor e a seta da categoria dependência e linha tracejada

#### Scenario: Direção preservada
- **WHEN** existe a aresta A → `consome` → B
- **THEN** a ponta da seta é desenhada junto de B, nunca junto de A

### Requirement: Agrupamento semântico
O visualizador SHALL oferecer os modos de agrupamento `nenhum` (padrão), `repo`, `tipo`, `tag` e `comunidade`. Cada nó visível pertence a exatamente um grupo: em `repo`, ao repo mais citado nas suas fontes (empate em ordem alfabética, e `workspace` quando não houver repo); em `tipo`, ao seu tipo; em `tag`, à sua tag mais frequente no grafo (empate em ordem alfabética, e `sem-tag` quando não houver tag); em `comunidade`, à comunidade calculada de forma determinística a partir da estrutura das arestas visíveis. Os grupos SHALL ser exibidos como regiões rotuladas com o nome completo e a contagem de nós e SHALL poder ser recolhidos em um único elemento ou expandidos individualmente. Com o layout de forças, cada grupo SHALL ser disposto como um bloco compacto, de forma determinística, e os blocos MUST NOT se sobrepor; o enquadramento inicial SHALL mostrar todos os blocos. As relações entre grupos diferentes SHALL ficar em segundo plano até serem destacadas.

#### Scenario: Agrupar por repo
- **WHEN** o usuário escolhe o agrupamento `repo`
- **THEN** cada nó aparece dentro da região do seu repo principal, e cada região mostra o nome do repo e a contagem de nós

#### Scenario: Blocos sem sobreposição
- **WHEN** o usuário escolhe o agrupamento `dominio` com o layout de forças
- **THEN** as regiões dos domínios não se sobrepõem e todas ficam visíveis na tela

#### Scenario: Recolher grupo
- **WHEN** o usuário recolhe o grupo `enginex-wallet`
- **THEN** os nós do grupo são substituídos por um único elemento com o nome e a contagem, e as arestas reais entre esse grupo e o resto aparecem agregadas, com a quantidade e os tipos de relação

#### Scenario: Comunidades determinísticas
- **WHEN** o usuário escolhe `comunidade` duas vezes, com os mesmos dados e filtros
- **THEN** a atribuição de nós a comunidades é idêntica nas duas vezes

### Requirement: Sidebar compacta com contagens
Cada seção de filtro SHALL poder ser recolhida e expandida, e o estado SHALL ser lembrado no navegador. Por padrão, só Status e Domínios ficam abertos; as demais facetas e a legenda começam recolhidas. O cabeçalho de cada seção SHALL resumir o estado ("todos" ou "k de n") e SHALL ficar realçado quando a seção estiver filtrando, para que um filtro ativo seja visível com a seção recolhida. Cada valor de filtro (status, tipo, relação, tag e repo) SHALL exibir a quantidade de itens que estariam visíveis com aquele valor, considerando os demais filtros ativos. Os valores com contagem zero ficam visualmente atenuados, e tipos de nó e de relação que não ocorrem no projeto MUST NOT ser listados. Os grupos de opções SHALL ter as ações "todos" e "nenhum", e as listas de tags e repos SHALL ter um campo para filtrar as opções por texto. A ação "Limpar filtros" da barra lateral SHALL aparecer só quando houver filtro fora do padrão.

#### Scenario: Contagem facetada
- **WHEN** o filtro de repo `enginex-wallet` está ativo
- **THEN** a contagem de cada tipo de nó reflete apenas os nós que também atendem ao filtro de repo

#### Scenario: Nenhum e todos
- **WHEN** o usuário clica em "nenhum" na seção de tipo de relação e depois em "todos"
- **THEN** primeiro nenhuma aresta é exibida, e depois todas as arestas que atendem aos demais filtros voltam, com a URL refletindo cada estado

#### Scenario: Filtro ativo com a seção recolhida
- **WHEN** o filtro de tipo de nó exclui algum tipo e a seção está recolhida
- **THEN** o cabeçalho da seção mostra "k de n" realçado
