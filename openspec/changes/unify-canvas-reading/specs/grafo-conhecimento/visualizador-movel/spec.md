## MODIFIED Requirements

### Requirement: Canvas organizado para leitura no celular
Em telas móveis, o leitor de canvases SHALL usar um modo compacto, decidido pela largura da janela do aparelho (e não pela do painel que o contém, de modo que o desktop não o ative). No modo compacto: o cabeçalho do canvas SHALL mostrar título, descrição e os nós explicados em uma única linha rolável, com estado, revisão, autor e tags recolhidos em "Detalhes do canvas" e sem trilha; a barra do índice SHALL ficar fixa no topo, com alvos de 44 px, e o índice expandido SHALL ocupar a largura da tela, rolando por dentro; com o Foco ligado, os botões anterior e próxima (48 px) SHALL ficar fixos na parte de baixo da tela; o botão de tema SHALL ficar oculto quando o leitor está encaixado (que segue o tema do grafo); grades de métricas SHALL comportar 2 colunas, e abas, tabelas, diagramas e código SHALL rolar dentro de si, sem rolagem horizontal da página.

#### Scenario: Cabeçalho enxuto
- **WHEN** um canvas abre em 360 px
- **THEN** os metadados aparecem recolhidos em "Detalhes do canvas" e o conteúdo começa logo abaixo do título e dos nós explicados

#### Scenario: Pular entre seções
- **WHEN** o usuário toca na barra do índice em 360 px e escolhe a seção "Detalhes"
- **THEN** a lista de seções aparece na largura da tela, e escolher "Detalhes" leva até a seção e recolhe a lista

#### Scenario: Guiado ao alcance do polegar
- **WHEN** o Foco está ligado em 360 px
- **THEN** "Anterior" e "Próxima" ficam fixos na base da tela

#### Scenario: Desktop sem modo compacto
- **WHEN** o canvas é encaixado em uma janela de 1440 px, mesmo com o painel estreito
- **THEN** o leitor não usa o modo compacto
