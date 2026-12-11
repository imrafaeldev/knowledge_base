## Purpose

Página de resultados do visualizador, no estilo do Google: mostra tudo o que a busca unificada encontrou no projeto, com destaque para a entidade principal, trechos, facetas e links que abrem o grafo ou o canvas no ponto certo.

## ADDED Requirements

### Requirement: Página de resultados
O visualizador SHALL ter a página `busca.html`, servida ao lado de `index.html` (no servidor, por projeto, e no build estático). A página SHALL ter um campo de busca no topo e mostrar os resultados do motor unificado com a contagem total ("N resultados"). A consulta e os filtros SHALL ficar na URL (`?q=`, `natureza`, `tipos`, `dominios`, `status`, `tarefa`), e abrir essa URL SHALL restaurar a mesma busca. Digitar SHALL atualizar os resultados sem recarregar a página, e Enter SHALL gravar a consulta no histórico do navegador. A página MUST ser somente leitura e funcionar offline.

#### Scenario: Abrir por URL
- **WHEN** o usuário abre `busca.html?q=saque%20kyc&natureza=no`
- **THEN** o campo mostra "saque kyc", só aparecem nós, e o total reflete o filtro

#### Scenario: Voltar no navegador
- **WHEN** o usuário busca `wallet`, depois `bonus`, e volta no navegador
- **THEN** a página mostra novamente os resultados de `wallet`

### Requirement: Resultados com trecho e links profundos
Cada resultado SHALL mostrar:
- um selo da natureza (o tipo do nó, ou "canvas");
- o título como link;
- o `id` do nó ou do canvas;
- o trecho, com as palavras casadas em destaque visual;
- o status (vencido, suspeito, obsoleto) ou o estado do canvas (desatualizado), quando for o caso.

Um nó SHALL abrir no grafo selecionado e centralizado (`index.html#sel=<id>`), e um canvas SHALL abrir encaixado (`index.html#c=<id>`). As seções casadas de um canvas SHALL aparecer embaixo dele como links diretos (`#c=<id>&secao=<secao>`), com seus trechos. O destaque MUST ser montado sem interpretar o texto como HTML.

#### Scenario: Ir para a seção certa
- **WHEN** o usuário clica numa seção listada embaixo de um canvas
- **THEN** o visualizador abre com o canvas encaixado, rolado até essa seção

#### Scenario: Texto com marcação
- **WHEN** o resumo de um nó contém `<script>`
- **THEN** a página mostra o texto literalmente, sem executá-lo

### Requirement: Cartão de destaque
Quando o primeiro resultado for um nó e (a) a consulta for igual ao título, a um apelido ou ao slug dele, ou (b) a pontuação dele for ao menos 1,5 vez a do segundo resultado, a página SHALL mostrar um cartão de destaque com:
- título, tipo, domínio, status e resumo;
- os apelidos;
- até 6 vizinhos diretos, ordenados por proximidade, cada um com a relação e o link;
- os canvases que citam o nó;
- os atalhos "Abrir no grafo" e "Ver vizinhança".

O cartão MUST NOT aparecer quando a condição não for satisfeita nem quando houver filtro de natureza `canvas`.

#### Scenario: Entidade principal
- **WHEN** o usuário busca `enginex-wallet`
- **THEN** aparece o cartão de destaque de `servico:enginex-wallet`, com vizinhos e canvases

#### Scenario: Consulta ambígua
- **WHEN** os dois primeiros resultados têm pontuações próximas e nenhum é igual à consulta
- **THEN** o cartão de destaque não aparece

### Requirement: Facetas
A página SHALL mostrar facetas de natureza, tipo, domínio, status e tarefa, cada opção com a contagem de resultados da consulta atual. A contagem de uma faceta SHALL considerar os filtros das outras facetas, mas não o da própria. Escolher opções SHALL filtrar os resultados e atualizar a URL. Um link "Limpar filtros" SHALL aparecer quando houver filtro ativo. Opções com contagem zero SHALL ficar ocultas, a não ser que estejam selecionadas.

#### Scenario: Filtrar por domínio
- **WHEN** o usuário marca o domínio `carteira` na faceta
- **THEN** só aparecem nós desse domínio, as contagens das outras facetas são recalculadas, e a URL ganha `dominios=carteira`

### Requirement: Resultados parciais e vazios
Quando a busca for parcial, a página SHALL avisar acima da lista "Nenhum resultado com todos os termos. Faltando: <termos>", com os termos ausentes riscados. Sem nenhum resultado, a página SHALL dizer isso e sugerir remover filtros, quando houver algum ativo.

#### Scenario: Termo ausente
- **WHEN** o usuário busca `notificacao xyzinexistente`
- **THEN** a página mostra os resultados de `notificacao` com o aviso "Faltando: ~~xyzinexistente~~"

### Requirement: Navegação por teclado, temas e celular
A tecla `/` SHALL focar o campo de busca, as setas SHALL percorrer os resultados, e Enter num resultado SHALL abri-lo. A página SHALL usar os temas do visualizador (o mesmo tema escolhido no grafo) e um link de volta ao grafo. Em telas de até 640 px:
- as facetas SHALL ficar recolhidas num botão "Filtros";
- o cartão de destaque SHALL vir antes da lista;
- MUST NOT haver rolagem horizontal.

#### Scenario: Celular
- **WHEN** a página é aberta com 360 px de largura e uma consulta com resultados
- **THEN** não há rolagem horizontal, as facetas ficam atrás do botão "Filtros", e os resultados são legíveis

#### Scenario: Tema compartilhado
- **WHEN** o usuário escolheu o tema pergaminho no grafo e abre a página de busca
- **THEN** a página aparece no tema pergaminho
