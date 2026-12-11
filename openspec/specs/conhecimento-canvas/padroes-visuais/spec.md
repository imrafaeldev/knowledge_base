# conhecimento-canvas/padroes-visuais Specification

## Purpose
Oferece ao agente padrões visuais escolhidos pela natureza da pergunta, com dados fechados e verificados, layout automático e procedência explícita, para explicar estrutura, ordem, causa e mudança sem desenhar à mão.

## Requirements

### Requirement: Envelope do bloco visual
O bloco `visual` SHALL ter `id`, `tipo: "visual"`, `padrao`, `dados` e, opcionalmente, `titulo`, `importancia` e `apresentacao` (`densidade` e `enfase: equilibrada|foco`). Nenhum outro campo é aceito. Um `padrao` desconhecido MUST falhar com a lista dos padrões aceitos na dica. Os ids de entidades e relações MUST ser únicos dentro do visual (entre todas as categorias), e toda relação MUST apontar para entidades do mesmo visual.

#### Scenario: Relação para entidade inexistente
- **WHEN** um visual `fluxo-dados` tem um fluxo com `de: "entrada"` e não há etapa `entrada`
- **THEN** a validação falha com `DSL_REFERENCIA_INVALIDA` no caminho `blocos[i].dados.fluxos[j].de`

### Requirement: Catálogo de padrões
O sistema SHALL aceitar os padrões abaixo, com estes dados e regras (entidades têm `id`, `rotulo`, `detalhes?` e `procedencia?`; relações têm `id`, `de`, `para`, `rotulo?`, `detalhes?` e `procedencia?`):

- `anatomia` — `partes` (1–30) com `pai?`; pais existentes e sem ciclos.
- `matriz` — `eixos.x` e `eixos.y` com `rotulo`, `baixo` e `alto`; `itens` (1–24) com `x` e `y` entre 0 e 1 (posições conceituais, não medidas).
- `maquina-estados` — `estados` (1–24) com `inicial?` (no máximo um) e `transicoes` (0–48) com `rotulo` e `condicao?`; ciclos e autotransições são válidos.
- `vista-explodida` — `camadas` (2–12), cada uma com `partes`, até 30 partes no total.
- `sequencia` — `participantes` (2–12) e `mensagens` (1–48) com `rotulo` e `natureza?` (`pedido|resposta|evento`); a ordem da lista é a ordem temporal.
- `causa-efeito` — `fatores` (2–30) com `natureza` (`causa|efeito`) e `ligacoes` (1–48); sem ciclos e sem autoligação.
- `espectro` — `eixo` com `rotulo`, `baixo` e `alto`; `itens` (1–24) com `posicao` entre 0 e 1.
- `antes-depois` — `antes` e `depois` com `id`, `rotulo` e `itens` (1–20 cada); `mudancas` (0–30) de um item do antes para um item do depois.
- `arvore-decisao` — `raiz`, `nos` (1–30) com `natureza` (`decisao|resultado`) e `ramos` (0–48) com `rotulo`; árvore conectada a partir da raiz, um pai por nó, decisões com pelo menos 2 saídas e resultados sem saída.
- `fluxo-dados` — `etapas` (2–30) com `natureza` (`origem|transformacao|destino`) e `fluxos` (1–48) com `rotulo`; ao menos uma origem e um destino; ciclos permitidos.
- `codigo-anotado` — `codigo` (texto inerte, até 20.000 caracteres), `linguagem?`, `arquivo?` e `anotacoes` (1–30) com `inicio`, `fim` e `texto`; linhas inteiras, base 1, inclusivas e dentro do trecho.
- `linha-tempo` — `eventos` (1–40) com `quando` (rótulo textual); a ordem da lista é a cronológica declarada.
- `barras` — `categorias` (1–12) e `series` (1–4) com `id`, `rotulo`, `valores` (um número por categoria) e `procedencia?`; `unidade?`; valores negativos são aceitos.
- `linhas` — `categorias` (2–24) e `series` (1–6), cada uma com um valor por categoria; `unidade?`; a ordem das categorias é a do eixo horizontal.
- `area` — mesma forma de `linhas`, desenhada com a área preenchida sob a linha.
- `pizza` — `categorias` (1–8) e exatamente uma série com valores ≥ 0 cuja soma é maior que zero; `unidade?`.
- `dispersao` — `pontos` (1–60) com `id`, `rotulo`, `x` e `y` numéricos e `procedencia?`; `eixoX?` e `eixoY?` nomeiam as medidas.
- `histograma` — `valores` (1–200 números), `bins?` (1–20), `unidade?` e `procedencia?`; as faixas e contagens são calculadas pelo leitor.

#### Scenario: Árvore de decisão com dois pais
- **WHEN** um nó da árvore é destino de dois ramos
- **THEN** a validação falha com `DSL_ESQUEMA_INVALIDO` e a dica explica que cada nó tem um único pai

#### Scenario: Causa e efeito com ciclo
- **WHEN** as ligações formam A → B → A
- **THEN** a validação falha indicando a ligação que fecha o ciclo

#### Scenario: Anotação fora do trecho
- **WHEN** uma anotação aponta a linha 40 de um trecho com 8 linhas
- **THEN** a validação falha no caminho da anotação com o total de linhas na dica

#### Scenario: Matriz fora do intervalo
- **WHEN** um item da matriz tem `x: 1.4`
- **THEN** a validação falha com a dica de que posições são conceituais entre 0 e 1

### Requirement: Procedência visível
Entidades e relações SHALL aceitar `procedencia` em `verificado` (observado nas fontes), `inferido` e `hipotetico`. O leitor SHALL exibir a procedência como texto (rótulo ou marca com nome acessível) e com estilo de traço, nunca apenas como cor. Sem procedência declarada, o leitor MUST NOT exibir o item como verificado.

#### Scenario: Relação hipotética
- **WHEN** uma ligação de `causa-efeito` tem `procedencia: hipotetico`
- **THEN** o leitor desenha a ligação tracejada e a lista textual a rotula como "hipotético"

### Requirement: Diagrama com layout automático
O bloco `diagrama` SHALL aceitar `nos` (1–60, com `id`, `rotulo`, `natureza?`, `grupo?`, `importancia?`, `no?` apontando um nó do kg e `procedencia?`), `arestas` (0–120, com `id?`, `de`, `para`, `rotulo?` e `procedencia?`), `direcao` (`LR` ou `TB`, padrão `LR`) e `distribuicao` (`camadas` ou `grupos`). Arestas MUST apontar para nós do diagrama e `no` MUST existir no grafo. O leitor SHALL calcular as posições em camadas (sem coordenadas do agente), de forma determinística, dimensionando os nós pelo conteúdo, sem sobreposição de nós, com os rótulos de aresta legíveis sobre fundo próprio. Com `distribuicao: grupos`, os nós SHALL ser organizados em faixas rotuladas pelo `grupo`. Em larguras abaixo de 640 px, um diagrama `LR` SHALL ser desenhado no eixo vertical.

#### Scenario: Layout determinístico
- **WHEN** o mesmo diagrama é aberto duas vezes
- **THEN** as posições de todos os nós são idênticas

#### Scenario: Tela estreita
- **WHEN** um diagrama `LR` é exibido com 360 px de largura
- **THEN** ele é desenhado de cima para baixo, sem rolagem horizontal da página

### Requirement: Interações locais e alternativa textual
Nos diagramas, nos grafos e nos padrões em forma de grafo, selecionar um nó (clique, toque ou Enter) SHALL destacar suas conexões e atenuar o resto; Escape ou um novo clique desfaz. O leitor SHALL oferecer aproximar, afastar, ajustar e tela cheia, operáveis por teclado. Todo visual SHALL ter uma alternativa textual acessível com todas as entidades, relações e procedências (por exemplo, a lista de adjacências em `<details>`), e as regiões roláveis SHALL ter nome acessível. A fonte MUST NOT diminuir para caber.

#### Scenario: Navegar pelo teclado
- **WHEN** o usuário foca um nó do diagrama e pressiona Enter
- **THEN** as conexões do nó ficam destacadas e o anúncio acessível informa o nó e o número de conexões

### Requirement: Renderização de todos os padrões
O leitor SHALL desenhar cada padrão de acordo com sua pergunta: regiões aninhadas (anatomia), plano com eixos e quadrantes (matriz), estados e transições (máquina de estados), faixas por camada (vista explodida), linhas de vida e mensagens em ordem (sequência), causas levando a efeitos (causa e efeito), trilho por item (espectro), colunas com mudanças declaradas (antes e depois), árvore com ramos rotulados (árvore de decisão), origens, transformações e destinos com símbolos próprios (fluxo de dados), código com notas ligadas às linhas nos dois sentidos (código anotado), eixo com marcos (linha do tempo) e gráficos estatísticos: barras agrupadas, linhas, área, pizza, dispersão e histograma, com unidade no eixo, legenda em texto e os valores numa tabela. Em telas estreitas, todos SHALL continuar legíveis sem rolagem horizontal da página (a região do gráfico pode rolar por dentro).

#### Scenario: Código anotado nos dois sentidos
- **WHEN** o usuário ativa uma anotação
- **THEN** as linhas correspondentes são destacadas; e, ao ativar uma linha anotada, a anotação correspondente é destacada
