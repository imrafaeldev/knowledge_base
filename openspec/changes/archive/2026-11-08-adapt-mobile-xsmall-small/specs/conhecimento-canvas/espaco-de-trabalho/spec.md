## MODIFIED Requirements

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

### Requirement: Navegar do canvas para o grafo sem sair
Dentro do canvas encaixado, ativar um nó do kg (os links de nós, os cartões com `no`, os nós de blocos `grafo` e de diagramas com `no`) SHALL selecionar e centralizar esse nó no grafo e atualizar o inspector em segundo plano, mantendo o canvas aberto e na mesma posição de leitura. A seleção SHALL ser anunciada. Em telas móveis, em que o canvas cobre o grafo, ativar o nó SHALL fechar a folha do canvas para mostrar o nó selecionado e centralizado, mantendo o canvas aberto em segundo plano e oferecendo o botão "Canvas" na faixa de prévia para voltar à mesma posição de leitura.

#### Scenario: Clicar num nó do canvas
- **WHEN** o usuário ativa o link do nó `servico:enginex-wallet` dentro do canvas
- **THEN** o nó fica selecionado e centralizado no grafo, e o canvas continua aberto na mesma seção

#### Scenario: Tocar num nó do canvas no celular
- **WHEN** o usuário toca no link do nó `servico:enginex-wallet` dentro do canvas em 360 px
- **THEN** a folha do canvas fecha, o nó aparece selecionado no grafo com a faixa de prévia, e "Canvas" na faixa volta ao canvas na mesma seção
