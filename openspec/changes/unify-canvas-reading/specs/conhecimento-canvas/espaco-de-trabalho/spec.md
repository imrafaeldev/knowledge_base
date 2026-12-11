## MODIFIED Requirements

### Requirement: Canvas encaixado ao lado do grafo
Abrir um canvas (pela barra lateral, pela paleta, pelo inspector ou por um link) SHALL exibi-lo no painel direito do visualizador do grafo, sem sair da página. Com um canvas aberto, o painel SHALL ter as abas **Inspector** e **Canvas**, e a aba Canvas SHALL usar uma largura de leitura própria (padrão de 46% da janela, entre 420 e 960 px), redimensionável pela borda e lembrada no navegador. Fechar o canvas SHALL devolver o painel ao inspector com a largura anterior. O canvas, a seção atual e o estado do Foco SHALL ficar na URL (`c`, `secao`, `foco`) junto com o estado do grafo, e abrir essa URL SHALL restaurar tudo; o legado `perfil` SHALL ser convertido como no leitor. Abrir ou fechar o canvas MUST NOT mover nós. As abas MUST ficar ocultas (não apenas sem destaque) enquanto não houver canvas aberto. Em telas móveis (ver `grafo-conhecimento/visualizador-movel`), o canvas SHALL abrir numa folha de tela inteira em vez de ao lado do grafo, sem largura de leitura redimensionável, com um botão para voltar ao grafo na barra do leitor.

#### Scenario: Abrir pela URL
- **WHEN** o visualizador é aberto com `#c=fluxo-de-saque&secao=validacao&foco=1`
- **THEN** o grafo aparece com o canvas encaixado à direita, com o Foco ligado na seção `validacao`

#### Scenario: Link antigo com perfil
- **WHEN** o visualizador é aberto com `#c=fluxo-de-saque&perfil=guiado&secao=validacao`
- **THEN** o canvas abre com o Foco ligado em `validacao`, e a URL do espaço passa a ter `foco=1` no lugar de `perfil`

#### Scenario: Fechar devolve o inspector
- **WHEN** o usuário fecha o canvas
- **THEN** o painel volta ao inspector com a largura de antes, a URL perde `c`, `secao` e `foco`, e as posições dos nós não mudam

#### Scenario: Abas só com canvas aberto
- **WHEN** nenhum canvas está aberto
- **THEN** as abas Inspector e Canvas não são visíveis, em qualquer largura

#### Scenario: Abrir pela URL no celular
- **WHEN** o visualizador é aberto em 360 px com `#c=fluxo-de-saque`
- **THEN** o canvas aparece numa folha de tela inteira, e o grafo fica disponível ao voltar pela barra inferior

### Requirement: Identidade única
O canvas encaixado MUST NOT ter cabeçalho próprio e SHALL usar a família tipográfica, a escala e os tokens de cor do visualizador do grafo no tema grafite. Os controles do canvas SHALL ficar em duas barras compactas dentro do painel: a do painel (fechar, enquadrar, abrir avulso) e a do índice do leitor (seção atual, índice e Foco); o tema SHALL seguir o grafo. Aberto diretamente, `canvas.html` SHALL redirecionar para o espaço único preservando canvas, seção, Foco (convertendo o legado `perfil`) e os filtros da galeria; com `?avulso=1`, SHALL exibir o leitor isolado com o mesmo cabeçalho de marca do grafo e um link de volta ao espaço.

#### Scenario: Link antigo
- **WHEN** alguém abre `canvas.html#c=fluxo-de-saque&perfil=guiado`
- **THEN** o navegador vai para o visualizador do grafo com esse canvas encaixado e o Foco ligado
