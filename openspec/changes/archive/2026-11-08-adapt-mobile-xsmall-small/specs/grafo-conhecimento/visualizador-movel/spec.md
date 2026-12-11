## Purpose

Torna o visualizador do grafo e dos canvases utilizável em celulares: o grafo ocupa a tela e todo o resto abre sob demanda, com navegação por polegar e alvos de toque adequados.

## ADDED Requirements

### Requirement: Faixas de tela móveis
O visualizador SHALL distinguir **xsmall** (largura menor que 480 px) e **small** (480 a 767 px), em retrato e em paisagem. Nessas faixas valem todas as exigências desta capacidade; a partir de 768 px o comportamento MUST permanecer o anterior.

#### Scenario: Tablet inalterado
- **WHEN** a janela tem 768 px de largura
- **THEN** a barra inferior de navegação, a faixa de prévia e o véu não aparecem

### Requirement: Grafo primeiro, uma folha por vez
Em telas móveis, o grafo SHALL ocupar toda a área central e os painéis de filtros, de detalhes e do canvas SHALL ser **folhas** que se sobrepõem ao grafo. Ao carregar, todas as folhas MUST estar fechadas, independentemente das preferências de painel salvas no desktop. No máximo uma folha SHALL estar aberta; abrir outra fecha a anterior. As folhas fechadas MUST ficar fora da ordem de tabulação e da árvore de acessibilidade. Uma folha SHALL fechar com Escape, tocando no véu atrás dela, ou escolhendo "Grafo" na barra inferior, e o foco SHALL voltar ao controle que a abriu. Nas folhas de detalhes e de filtros a largura SHALL ser a da tela em xsmall e até 420 px em small; a folha do canvas SHALL ocupar a tela inteira.

#### Scenario: Primeira abertura
- **WHEN** o visualizador abre em 360 px com preferências de painéis abertos salvas pelo desktop
- **THEN** o grafo está visível e nenhuma folha está aberta

#### Scenario: Trocar de folha
- **WHEN** a folha de filtros está aberta e o usuário toca em "Detalhes"
- **THEN** a folha de filtros fecha e a de detalhes abre, sem as duas visíveis ao mesmo tempo

### Requirement: Barra inferior de navegação
Em telas móveis, uma barra fixa na parte de baixo SHALL oferecer "Grafo", "Explorar" (filtros), "Detalhes" (inspector) e, quando o projeto tiver canvases, "Canvas". Cada botão MUST ter pelo menos 48 px de altura e rótulo visível, o botão da folha aberta (ou "Grafo", sem folha) SHALL ter `aria-current`, e a barra SHALL respeitar a área segura inferior do aparelho. "Canvas" SHALL abrir o canvas aberto ou, se não houver, a lista de canvases dentro de "Explorar".

#### Scenario: Navegar pela barra
- **WHEN** o usuário toca em "Explorar", depois em "Grafo"
- **THEN** a folha de filtros abre e em seguida fecha, e "Grafo" fica marcado como atual

### Requirement: Cabeçalho compacto
Em telas móveis, o cabeçalho SHALL mostrar apenas o ícone da marca e um botão de busca que abre a paleta de comandos, ocupando uma única linha de até 56 px, sem subtítulo, contagens nem botões de painéis (a barra inferior os substitui). A ajuda SHALL continuar acessível pela paleta.

#### Scenario: Busca no celular
- **WHEN** o usuário toca no botão de busca do cabeçalho em 360 px
- **THEN** a paleta abre ocupando a largura da tela e o campo recebe o foco

### Requirement: Faixa de prévia ao selecionar
Em telas móveis, selecionar um nó (por toque ou por outra fonte) SHALL exibir, acima da barra inferior, uma faixa com o título, o tipo e o status do nó, e o botão "Detalhes". Com um canvas aberto, a faixa SHALL ter também o botão "Canvas". A faixa MUST NOT abrir folhas sozinha, MUST sumir quando a seleção é removida e MUST NOT cobrir os controles de zoom.

#### Scenario: Tocar num nó
- **WHEN** o usuário toca num nó do grafo
- **THEN** aparece a faixa com o título do nó e o botão "Detalhes", e nenhuma folha abre

### Requirement: Alvos de toque e campos
Em telas móveis, os controles principais (barra inferior, botões do cabeçalho, itens e chips de filtro, itens de canvas, botões da toolbar contextual, controles de zoom e botões do leitor) SHALL ter pelo menos 44 × 44 px, e todo controle interativo visível SHALL ter pelo menos 24 × 24 px. Campos de texto e seletores SHALL usar fonte de 16 px ou mais.

#### Scenario: Alvos mínimos
- **WHEN** a folha de filtros está aberta em 360 px
- **THEN** nenhum controle principal visível mede menos de 44 px de altura ou largura, e nenhum controle visível mede menos de 24 px

### Requirement: Controles do grafo para toque
Em telas móveis, o grafo SHALL responder a arrastar com um dedo (mover), pinça com dois dedos (zoom) e toque (selecionar; no fundo, limpar a seleção). Os controles de zoom SHALL ficar acima da barra inferior e da faixa de prévia, o minimapa e a barra de status MUST ficar ocultos, e a toolbar contextual SHALL mostrar só ícones e permanecer dentro da tela.

#### Scenario: Toolbar no celular
- **WHEN** um nó é selecionado em 360 px
- **THEN** a toolbar contextual aparece só com ícones, inteira dentro da área do grafo

### Requirement: Sem rolagem horizontal
Em larguras de 320 a 767 px, em retrato e em paisagem, a página MUST NOT ter rolagem horizontal em nenhum estado (grafo, cada folha, paleta, ajuda e canvas aberto). Conteúdo mais largo que a tela (tabelas, diagramas, código) SHALL rolar dentro de regiões próprias e nomeadas.

#### Scenario: Estados em 320 px
- **WHEN** cada folha é aberta em 320 px
- **THEN** a largura de rolagem do documento não excede a da janela

### Requirement: Canvas organizado para leitura no celular
Em telas móveis, o leitor de canvases SHALL usar um modo compacto, decidido pela largura da janela do aparelho (e não pela do painel que o contém, de modo que o desktop não o ative). No modo compacto: o cabeçalho do canvas SHALL mostrar título, descrição e os nós explicados em uma única linha rolável, com estado, revisão, autor e tags recolhidos em "Detalhes do canvas" e sem trilha; no modo Explorar, os títulos das seções SHALL formar uma faixa de chips fixa no topo, com a seção atual marcada e rolagem até a seção ao tocar; no modo Guiado, os botões anterior e próxima (48 px) SHALL ficar fixos na parte de baixo da tela, e a barra de navegação do topo MUST NOT aparecer; a barra de modos de leitura SHALL ocupar a largura da tela com alvos de 44 px e rolar junto com o conteúdo; o botão de tema SHALL ficar oculto quando o leitor está encaixado (que segue o tema do grafo); grades de métricas SHALL comportar 2 colunas, e abas, tabelas, diagramas e código SHALL rolar dentro de si, sem rolagem horizontal da página.

#### Scenario: Cabeçalho enxuto
- **WHEN** um canvas abre em 360 px
- **THEN** os metadados aparecem recolhidos em "Detalhes do canvas" e o conteúdo começa logo abaixo do título e dos nós explicados

#### Scenario: Pular entre seções
- **WHEN** o usuário toca no chip "Detalhes" da faixa de seções
- **THEN** a página rola até a seção e o chip fica marcado como atual

#### Scenario: Guiado ao alcance do polegar
- **WHEN** o canvas está no modo Guiado em 360 px
- **THEN** "Anterior" e "Próxima" ficam fixos na base da tela, e a navegação do topo não é exibida

#### Scenario: Desktop sem modo compacto
- **WHEN** o canvas é encaixado em uma janela de 1440 px, mesmo com o painel estreito
- **THEN** o leitor não usa o modo compacto
