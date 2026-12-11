# conhecimento-canvas/leitor Specification

## Purpose
Permite que pessoas encontrem e leiam os canvases do kg no navegador, offline e somente leitura, com composição adaptativa, temas, modos de leitura e ligação de ida e volta com o grafo.

## Requirements

### Requirement: Galeria de canvases
A galeria SHALL viver na seção "Canvases" da barra lateral do espaço único, listando os canvases do projeto com título, estado (`atual` ou `desatualizado`, e o estado da revisão em coleções deep), quantidade de nós ligados e, na dica, descrição, revisão, data e autor da última revisão. A galeria SHALL oferecer busca textual com as regras da busca do grafo e o filtro pelo nó selecionado. O leitor avulso (`canvas.html?avulso=1`) SHALL manter a galeria em página própria, com os filtros por nó e tag na URL. Sem canvases, a galeria avulsa SHALL explicar como criar um com a CLI.

#### Scenario: Buscar sem acento
- **WHEN** existe um canvas com título "Validação de saque" e o usuário digita "validacao"
- **THEN** a galeria mostra esse canvas

#### Scenario: Filtro por nó vindo do grafo
- **WHEN** um nó está selecionado e o usuário liga o filtro "do nó selecionado"
- **THEN** a galeria mostra apenas os canvases que citam esse nó

### Requirement: Leitura de um canvas
Com `#c=<id>` na URL, a página SHALL exibir o canvas: título, descrição, tags, autoria e revisão, nós ligados (com link para o grafo), fontes, os blocos do topo e as seções. Todos os tipos de bloco do contrato SHALL ser renderizados. Um tipo desconhecido SHALL aparecer como um aviso discreto com o tipo, sem quebrar o resto. Um canvas inexistente SHALL mostrar uma mensagem com link para a galeria.

#### Scenario: Bloco de tipo desconhecido
- **WHEN** o documento contém um bloco de um tipo que esta versão do leitor não conhece
- **THEN** o leitor mostra "bloco não suportado: <tipo>" no lugar dele e renderiza os demais

### Requirement: Composição adaptativa
O número de colunas de `cartoes`, `metrica` agrupadas, `etapas` e `grade` SHALL ser calculado a partir da quantidade de itens e da largura disponível medida, entre 1 e 4 colunas, respeitando uma largura mínima de cartão. Entre as opções que cabem, SHALL preferir a que não deixa um item sozinho na última linha e, depois, a de menos linhas. A composição SHALL ser recalculada quando a largura mudar. `importancia: primaria` aumenta o destaque do bloco, `apoio` o reduz; `composicao: assimetrica` dá ao primeiro item cerca de 60% da linha; `span` faz o bloco ocupar mais colunas da grade, limitado às colunas reais.

#### Scenario: Evitar órfão
- **WHEN** um bloco `cartoes` tem 4 itens numa largura que comporta 3 colunas
- **THEN** o leitor usa 2 colunas (2 linhas de 2), e não 3 + 1

#### Scenario: Tela estreita
- **WHEN** a largura disponível é de 320 px
- **THEN** os cartões ficam em 1 coluna e não há rolagem horizontal na página

### Requirement: Temas
O leitor SHALL oferecer os temas `grafite`, `forja`, `ultravioleta` e `acido` (escuros) e `papel`, `pergaminho`, `algodao-doce` e `maresia` (claros), os mesmos do visualizador do grafo. Avulso, o tema inicial vem do documento; o usuário SHALL poder escolher outro num seletor que mostra cada tema com as próprias cores, e a escolha SHALL ser lembrada no navegador por canvas. Encaixado ao lado do grafo, o leitor SHALL usar o tema do visualizador. Todos os temas MUST atender contraste WCAG AA para texto.

#### Scenario: Preferência do leitor
- **WHEN** o documento declara `tema: grafite` e o usuário escolhe `papel` no seletor
- **THEN** a página passa ao tema claro e, ao recarregar, continua em `papel`

### Requirement: Modos de leitura
O leitor SHALL oferecer três modos: **Guiado** (uma seção por vez, com posição "i de N" e botões anterior/próxima, sem cortar o conteúdo da seção), **Explorar** (todas as seções em leitura contínua; padrão) e **Visão geral** (sumário com títulos e leads das seções; cada entrada abre a seção no modo Explorar). O documento SHALL poder declarar a preferência inicial em `apresentacao: {perfil: guiado|explorar|visao-geral}`. O modo e a seção ficam na URL (`#c=<id>&perfil=guiado&secao=<id>`), e a URL válida prevalece sobre a preferência do documento. Perfil inválido usa a preferência do documento ou Explorar; seção inválida usa a primeira. Um documento sem `secoes` é uma unidade de leitura única nos três modos. Os modos MUST NOT alterar o documento.

#### Scenario: Link para uma seção no modo guiado
- **WHEN** a página é aberta com `#c=fluxo-de-saque&perfil=guiado&secao=validacao`
- **THEN** só a seção `validacao` aparece, com "2 de 4" e os botões anterior e próxima

#### Scenario: Teclado no modo guiado
- **WHEN** o modo é Guiado e o usuário pressiona a seta para a direita fora de um campo de texto
- **THEN** o leitor vai para a próxima seção e atualiza a URL

### Requirement: Checklist local
O bloco `checklist` SHALL permitir marcar e desmarcar itens. O estado SHALL ser guardado só no navegador, por canvas, bloco e item, e o leitor MUST NOT gravar nada no servidor. Sem armazenamento disponível, a checklist continua operável durante a visita.

#### Scenario: Marcar sem escrever
- **WHEN** o usuário marca um item e recarrega a página
- **THEN** o item continua marcado e nenhuma requisição diferente de GET foi feita

### Requirement: Histórico e desatualização visíveis
O leitor SHALL mostrar a revisão atual e o histórico (revisão, data, autor, nota). Um canvas `desatualizado` SHALL exibir um aviso no topo com as divergências e o comando da CLI para revisá-lo, pronto para copiar.

#### Scenario: Canvas desatualizado
- **WHEN** o canvas tem `estado: desatualizado` com a divergência `nó alterado: servico:enginex-wallet`
- **THEN** o topo mostra o aviso com essa divergência e o comando `kg canvas atualizar ... --revisar`

### Requirement: Atualização ao vivo
Enquanto a página está aberta, o leitor SHALL verificar periodicamente (no máximo a cada 3 s, só com a aba visível) se a revisão do canvas mudou e, se mudou, renderizar a nova versão preservando o modo, a seção e a posição de rolagem quando possível, e anunciar a mudança.

#### Scenario: Outro agente atualiza o canvas
- **WHEN** um agente grava a revisão 5 enquanto a revisão 4 está aberta
- **THEN** em até 3 s a página mostra a revisão 5, no mesmo modo e seção

### Requirement: Ponte com o grafo
Itens de `cartoes` com `no`, os nós listados em `nos`, os nós do bloco `grafo` e os nós de diagramas com `no` SHALL ser links para o nó no grafo. No espaço único, ativá-los SHALL focar o nó no grafo sem sair do canvas; no leitor avulso, SHALL abrir o espaço único com o nó selecionado. O bloco `grafo` SHALL desenhar os nós citados (e vizinhos até a profundidade pedida, pelas relações pedidas) com o tipo, o título e o status atual do grafo (vencido, suspeito e obsoleto destacados), e as arestas entre eles com o tipo da relação. Nós citados que não existem mais SHALL aparecer como ausentes.

#### Scenario: Status vivo
- **WHEN** um nó citado num bloco `grafo` está vencido no grafo atual
- **THEN** o bloco o mostra com a marca de vencido, sem que o canvas tenha sido alterado

#### Scenario: Foco sem sair
- **WHEN** o canvas está encaixado e o usuário ativa um cartão com `no`
- **THEN** o nó é focado no grafo e o canvas continua aberto

### Requirement: Acessível, offline e somente leitura
O leitor MUST funcionar sem rede externa e sem etapa de build, reusando as bibliotecas já vendorizadas. Ele MUST NOT fazer requisições diferentes de GET. A página SHALL ser operável por teclado, ter marcos e nomes acessíveis, passar na verificação automática WCAG A/AA sem violações graves, refluir sem rolagem horizontal em 320 px e com zoom de 200%, e respeitar a preferência de movimento reduzido.

#### Scenario: Verificação automática
- **WHEN** a verificação de acessibilidade roda na galeria e num canvas com todos os tipos de bloco, em todos os temas
- **THEN** não há violações de impacto grave ou crítico
