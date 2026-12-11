# grafo-conhecimento/visualizador Specification

## Purpose
Oferece uma ferramenta web local para pessoas explorarem visualmente o grafo de conhecimento. Com ela, é possível buscar, filtrar e inspecionar nós e relações, e identificar o conhecimento vencido, suspeito ou pouco consolidado.

## Requirements

### Requirement: Servidor local sem dependências externas
O sistema SHALL oferecer um comando que serve o visualizador e o `knowledge/graph.json` em `http://127.0.0.1:<porta>`, com porta configurável e padrão 8765. O visualizador MUST funcionar offline, sem etapa de build e sem buscar recursos na internet.

#### Scenario: Iniciar visualizador
- **WHEN** o usuário executa o comando de servir
- **THEN** o terminal mostra a URL local, e a página carrega o grafo atual

#### Scenario: Porta ocupada
- **WHEN** a porta padrão está em uso
- **THEN** o comando falha com mensagem clara e sugere a opção de porta

### Requirement: Renderização interativa
O visualizador SHALL desenhar o grafo com layout de forças, em que a distância entre nós reflete a `proximidade` das arestas. Cada `tipo` de nó tem cor própria, e cada `nivel` de consolidação tem uma borda distinta. O visualizador SHALL permitir zoom, arrastar e centralizar em um nó.

#### Scenario: Diferenciação visual de estado
- **WHEN** o grafo contém nós `ativo`, `vencido`, `suspeito` e `obsoleto`
- **THEN** cada status é distinguível visualmente, com uma legenda que explica o código, e `obsoleto` fica oculto por padrão

### Requirement: Busca
O visualizador SHALL oferecer um campo de busca textual com as mesmas regras da busca da CLI (sem diferenciar maiúsculas nem acentos, cobrindo nós e descrições de arestas). Os resultados aparecem em lista, e um clique centraliza e seleciona o nó.

#### Scenario: Buscar e focar
- **WHEN** o usuário digita `rollover` e clica no primeiro resultado
- **THEN** o grafo centraliza nesse nó, destaca a vizinhança imediata e esmaece o restante

### Requirement: Filtros combináveis
O visualizador SHALL permitir filtrar por tipo de nó, tipo de relação, tag, repo de origem das fontes, status, faixa de nível de consolidação, proximidade mínima e "vence em até N dias". Os filtros MUST ser combináveis, e o estado deles MUST ficar refletido na URL, para que a visão possa ser compartilhada.

#### Scenario: Visão de manutenção
- **WHEN** o usuário filtra status `vencido` + `suspeito` e repo `enginex-payment`
- **THEN** só os nós que atendem a todos os critérios (e as arestas entre eles) ficam visíveis, e a URL contém esses filtros

#### Scenario: Recarregar URL filtrada
- **WHEN** o usuário abre uma URL com parâmetros de filtro
- **THEN** o visualizador aplica os filtros ao carregar

### Requirement: Painel de detalhes
Ao selecionar um nó ou uma aresta, o visualizador SHALL exibir: título, tipo, resumo, detalhes renderizados em Markdown, tags, fontes (com repo, caminho e linhas), bloco de ciclo de vida (nível, sequência estável, validado em, próxima revisão, status e histórico) e a lista de relações de entrada e de saída com descrição e proximidade. Cada relação é clicável, para navegar até o nó vizinho.

#### Scenario: Navegação pelo painel
- **WHEN** o usuário seleciona `servico:enginex-wallet` e clica na relação `publica → evento:wallet-debited`
- **THEN** o visualizador seleciona e centraliza o nó do evento, e o painel mostra os detalhes dele

### Requirement: Somente leitura
O visualizador MUST ser somente leitura. Ele não altera o grafo e, para escrever, indica o comando da CLI equivalente (por exemplo, o comando de revalidação do item selecionado, pronto para copiar).

#### Scenario: Copiar comando de revalidação
- **WHEN** o usuário seleciona um nó vencido
- **THEN** o painel mostra o comando de revalidação desse nó, com botão de copiar

### Requirement: Escala
O visualizador SHALL continuar utilizável com pelo menos 3.000 nós e 10.000 arestas. Acima de um limite configurável de nós visíveis, ele mostra apenas o resultado dos filtros ou da busca, junto de um aviso.

#### Scenario: Grafo grande sem filtro
- **WHEN** o grafo tem mais nós que o limite de renderização e nenhum filtro está ativo
- **THEN** o visualizador exibe os nós de maior grau até o limite, com um aviso sugerindo filtrar

### Requirement: Rotas de canvas somente leitura
O servidor do visualizador SHALL servir `GET /canvas/indice.json` (resumo de cada canvas do projeto: `id`, `titulo`, `descricao`, `tags`, `revisao`, `atualizadoEm`, `atualizadoPor`, `nos`, `estado` e os campos de resumo das demais capacidades) e `GET /canvas/<id>.json` (o documento completo), sempre sem cache. Um id inválido ou inexistente MUST responder 404 sem expor caminhos do disco. Escritas continuam recusadas com 405.

#### Scenario: Canvas inexistente
- **WHEN** o navegador pede `/canvas/../graph.json` ou `/canvas/nao-existe.json`
- **THEN** o servidor responde 404

#### Scenario: Índice reflete gravações sem reiniciar
- **WHEN** um agente cria um canvas com o servidor no ar
- **THEN** a próxima leitura de `/canvas/indice.json` já o inclui

### Requirement: Canvases do nó no inspector
Ao selecionar um nó que é citado por algum canvas, o topo do inspector do grafo SHALL mostrar os canvases que o explicam (título e estado), e escolher um SHALL abri-lo encaixado ao lado do grafo. Para nós sem canvas, o inspector MUST permanecer como antes. A paleta de comandos SHALL ter a ação "Abrir canvases", que leva à seção Canvases da barra lateral.

#### Scenario: Nó sem canvas
- **WHEN** o projeto não tem canvases
- **THEN** o inspector e o resto do visualizador ficam idênticos ao comportamento anterior

### Requirement: Temas do visualizador
O visualizador SHALL oferecer os temas `grafite`, `forja`, `ultravioleta` e `acido` (escuros) e `papel`, `pergaminho`, `algodao-doce` e `maresia` (claros), com `grafite` como padrão. O usuário SHALL poder escolher o tema num seletor aberto pelo cabeçalho ou pela paleta, que mostra cada tema com as próprias cores; a escolha SHALL ser lembrada no navegador. A troca MUST acontecer sem recarregar a página, sem recriar elementos e sem mover nós, repintando grafo, fundo, minimapa, legenda, filtros e inspector. Todas as cores MUST vir dos tokens do tema ativo, e todo tema MUST atender contraste WCAG AA para texto e 3:1 para anéis de status e foco.

#### Scenario: Troca de tema
- **WHEN** o usuário escolhe `pergaminho` no seletor com o grafo aberto
- **THEN** interface e grafo passam às cores do tema, os nós continuam nas mesmas posições e, ao recarregar, o tema continua `pergaminho`

#### Scenario: Preferência inválida
- **WHEN** o navegador guarda um tema que não existe
- **THEN** o visualizador abre em `grafite`
