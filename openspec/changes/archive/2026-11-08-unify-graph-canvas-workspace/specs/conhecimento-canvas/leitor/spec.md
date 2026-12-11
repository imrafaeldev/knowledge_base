## MODIFIED Requirements

### Requirement: Galeria de canvases
A galeria SHALL viver na seção "Canvases" da barra lateral do espaço único, listando os canvases do projeto com título, estado (`atual` ou `desatualizado`, e o estado da revisão em coleções deep), quantidade de nós ligados e, na dica, descrição, revisão, data e autor da última revisão. A galeria SHALL oferecer busca textual com as regras da busca do grafo e o filtro pelo nó selecionado. O leitor avulso (`canvas.html?avulso=1`) SHALL manter a galeria em página própria, com os filtros por nó e tag na URL. Sem canvases, a galeria avulsa SHALL explicar como criar um com a CLI.

#### Scenario: Buscar sem acento
- **WHEN** existe um canvas com título "Validação de saque" e o usuário digita "validacao"
- **THEN** a galeria mostra esse canvas

#### Scenario: Filtro por nó vindo do grafo
- **WHEN** um nó está selecionado e o usuário liga o filtro "do nó selecionado"
- **THEN** a galeria mostra apenas os canvases que citam esse nó

### Requirement: Ponte com o grafo
Itens de `cartoes` com `no`, os nós listados em `nos`, os nós do bloco `grafo` e os nós de diagramas com `no` SHALL ser links para o nó no grafo. No espaço único, ativá-los SHALL focar o nó no grafo sem sair do canvas; no leitor avulso, SHALL abrir o espaço único com o nó selecionado. O bloco `grafo` SHALL desenhar os nós citados (e vizinhos até a profundidade pedida, pelas relações pedidas) com o tipo, o título e o status atual do grafo (vencido, suspeito e obsoleto destacados), e as arestas entre eles com o tipo da relação. Nós citados que não existem mais SHALL aparecer como ausentes.

#### Scenario: Status vivo
- **WHEN** um nó citado num bloco `grafo` está vencido no grafo atual
- **THEN** o bloco o mostra com a marca de vencido, sem que o canvas tenha sido alterado

#### Scenario: Foco sem sair
- **WHEN** o canvas está encaixado e o usuário ativa um cartão com `no`
- **THEN** o nó é focado no grafo e o canvas continua aberto
