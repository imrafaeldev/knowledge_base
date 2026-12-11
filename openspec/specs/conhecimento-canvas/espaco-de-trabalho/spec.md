# conhecimento-canvas/espaco-de-trabalho Specification

## Purpose
Faz do grafo e dos canvases um único espaço de trabalho: explicações abertas ao lado do grafo que explicam, com destaque e navegação nos dois sentidos, busca e identidade únicas.

## Requirements

### Requirement: Canvas encaixado ao lado do grafo
Abrir um canvas (pela barra lateral, pela paleta, pelo inspector ou por um link) SHALL exibi-lo no painel direito do visualizador do grafo, sem sair da página. Com um canvas aberto, o painel SHALL ter as abas **Inspector** e **Canvas**, e a aba Canvas SHALL usar uma largura de leitura própria (padrão de 46% da janela, entre 420 e 960 px), redimensionável pela borda e lembrada no navegador. Fechar o canvas SHALL devolver o painel ao inspector com a largura anterior. O canvas, o modo de leitura e a seção SHALL ficar na URL (`c`, `perfil`, `secao`) junto com o estado do grafo, e abrir essa URL SHALL restaurar tudo. Abrir ou fechar o canvas MUST NOT mover nós. As abas MUST ficar ocultas (não apenas sem destaque) enquanto não houver canvas aberto. Em telas móveis (ver `grafo-conhecimento/visualizador-movel`), o canvas SHALL abrir numa folha de tela inteira em vez de ao lado do grafo, sem largura de leitura redimensionável, com um botão para voltar ao grafo na barra do leitor.

#### Scenario: Abrir pela URL
- **WHEN** o visualizador é aberto com `#c=fluxo-de-saque&perfil=guiado&secao=validacao`
- **THEN** o grafo aparece com o canvas encaixado à direita, no modo guiado e na seção `validacao`

#### Scenario: Fechar devolve o inspector
- **WHEN** o usuário fecha o canvas
- **THEN** o painel volta ao inspector com a largura de antes, a URL perde `c`, `perfil` e `secao`, e as posições dos nós não mudam

#### Scenario: Abas só com canvas aberto
- **WHEN** nenhum canvas está aberto
- **THEN** as abas Inspector e Canvas não são visíveis, em qualquer largura

#### Scenario: Abrir pela URL no celular
- **WHEN** o visualizador é aberto em 360 px com `#c=fluxo-de-saque`
- **THEN** o canvas aparece numa folha de tela inteira, e o grafo fica disponível ao voltar pela barra inferior

### Requirement: O grafo destaca o canvas aberto
Com um canvas aberto, os nós do grafo citados por ele (em `nos`, em cartões, em blocos `grafo` e em nós de `diagrama`) SHALL ganhar um anel próprio, distinto da seleção, da busca, do impacto e do caminho, e a legenda SHALL explicá-lo. Os citados ocultos pelos filtros SHALL ser trazidos à visão e marcados como tal. Uma ação "Enquadrar nós do canvas" SHALL ajustar a visão a eles. Fechar o canvas SHALL remover o destaque.

#### Scenario: Nó citado oculto pelo filtro
- **WHEN** um canvas cita um nó obsoleto e o filtro de status esconde obsoletos
- **THEN** o nó aparece no grafo com o anel do canvas e a marca de trazido à visão, sem mudar os filtros

### Requirement: Navegar do canvas para o grafo sem sair
Dentro do canvas encaixado, ativar um nó do kg (os links de nós, os cartões com `no`, os nós de blocos `grafo` e de diagramas com `no`) SHALL selecionar e centralizar esse nó no grafo e atualizar o inspector em segundo plano, mantendo o canvas aberto e na mesma posição de leitura. A seleção SHALL ser anunciada. Em telas móveis, em que o canvas cobre o grafo, ativar o nó SHALL fechar a folha do canvas para mostrar o nó selecionado e centralizado, mantendo o canvas aberto em segundo plano e oferecendo o botão "Canvas" na faixa de prévia para voltar à mesma posição de leitura.

#### Scenario: Clicar num nó do canvas
- **WHEN** o usuário ativa o link do nó `servico:enginex-wallet` dentro do canvas
- **THEN** o nó fica selecionado e centralizado no grafo, e o canvas continua aberto na mesma seção

#### Scenario: Tocar num nó do canvas no celular
- **WHEN** o usuário toca no link do nó `servico:enginex-wallet` dentro do canvas em 360 px
- **THEN** a folha do canvas fecha, o nó aparece selecionado no grafo com a faixa de prévia, e "Canvas" na faixa volta ao canvas na mesma seção

### Requirement: Nós com canvas marcados
Todo nó citado por pelo menos um canvas SHALL exibir no grafo um selo de documento, sem esconder os selos de saúde. A dica do nó SHALL informar quantos canvases o explicam, e o topo do inspector SHALL listar esses canvases, cada um abrindo no painel encaixado.

#### Scenario: Abrir pelo inspector
- **WHEN** o usuário seleciona um nó explicado por dois canvases e escolhe o primeiro no topo do inspector
- **THEN** esse canvas abre encaixado, e o nó selecionado continua destacado

### Requirement: Canvases na barra lateral
Quando o projeto tiver canvases, a barra lateral SHALL ter a seção "Canvases" com a lista (título, estado, quantidade de nós e, em coleções deep, o estado da revisão), um campo de busca com as regras da busca do grafo e o filtro "do nó selecionado". O canvas aberto SHALL aparecer marcado na lista. A seção SHALL ser recolhível como as demais, e MUST NOT aparecer em projetos sem canvases.

#### Scenario: Buscar canvas pela barra lateral
- **WHEN** o usuário digita "pendente" na busca da seção Canvases
- **THEN** a lista mostra só os canvases que correspondem, e escolher um o abre encaixado

### Requirement: Busca unificada
A paleta de comandos SHALL retornar canvases junto com os nós (seção "Canvases"), pela busca sobre título, descrição e tags, e escolher um canvas SHALL abri-lo encaixado. O campo de busca do topo SHALL indicar que a paleta busca nós e canvases.

#### Scenario: Achar canvas pela paleta
- **WHEN** o usuário abre a paleta e digita "kyc"
- **THEN** aparecem nós e canvases, e escolher um canvas o abre ao lado do grafo

### Requirement: Identidade única
O canvas encaixado MUST NOT ter cabeçalho próprio e SHALL usar a família tipográfica, a escala e os tokens de cor do visualizador do grafo, no tema ativo do visualizador (trocar o tema do grafo troca o do canvas encaixado). Os controles do canvas (modo de leitura, fechar, enquadrar, abrir avulso) SHALL ficar numa barra compacta dentro do painel. Aberto diretamente, `canvas.html` SHALL redirecionar para o espaço único preservando canvas, modo, seção e os filtros da galeria; com `?avulso=1`, SHALL exibir o leitor isolado com o mesmo cabeçalho de marca do grafo e um link de volta ao espaço.

#### Scenario: Link antigo
- **WHEN** alguém abre `canvas.html#c=fluxo-de-saque&perfil=guiado`
- **THEN** o navegador vai para o visualizador do grafo com esse canvas encaixado no modo guiado

### Requirement: Sem canvases, nada muda
Em projetos sem canvases, o visualizador do grafo MUST permanecer idêntico ao comportamento anterior: sem abas no painel, sem seção na barra lateral, sem selos de documento e sem requisições além da leitura do índice de canvases.

#### Scenario: Projeto sem canvases
- **WHEN** o índice de canvases está vazio
- **THEN** a página, o inspector e a legenda ficam como antes desta mudança
