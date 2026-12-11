## ADDED Requirements

### Requirement: Leitura única com índice
O leitor SHALL apresentar o canvas como uma única leitura: o documento contínuo (blocos do topo seguidos das seções) acompanhado de um **índice**. O índice SHALL ficar numa barra fixa no topo do leitor, mostrando a seção atual, a posição ("2 de 4") e o progresso de leitura, e SHALL poder ser expandido na lista completa de seções, com título, pergunta e lead de cada uma, a seção atual marcada (`aria-current`) e as já lidas indicadas em texto, não só por cor. Escolher uma seção no índice SHALL levar a ela e recolher o índice. Um documento sem `secoes` MUST NOT exibir índice nem Foco. O leitor MUST NOT oferecer seletor de modos de leitura nem alterar o documento.

#### Scenario: Índice expandido
- **WHEN** o usuário expande o índice de um canvas com 4 seções, lendo a segunda, depois de ter lido a primeira
- **THEN** a lista mostra as 4 seções com título e lead, a segunda marcada como atual e a primeira marcada como lida

#### Scenario: Ir pelo índice
- **WHEN** o usuário escolhe a seção "Detalhes" no índice expandido
- **THEN** a leitura vai até essa seção, o índice recolhe e a barra passa a mostrar "Detalhes"

#### Scenario: Documento sem seções
- **WHEN** o canvas tem só `blocos`
- **THEN** o documento aparece sem barra de índice e sem botão Foco

### Requirement: Foco
A barra do índice SHALL ter o botão **Foco** (`aria-pressed`). Com o Foco ligado, o leitor SHALL mostrar apenas a seção atual (os blocos do topo junto da primeira seção), com anterior e próxima, sem cortar o conteúdo da seção. As setas esquerda e direita, fora de campos de texto, SHALL ir para a seção anterior e para a próxima. Ligar o Foco SHALL abrir a seção que estava sendo lida; desligá-lo SHALL voltar ao documento contínuo, na mesma seção, sem voltar ao topo. Mudar de seção no Foco SHALL levar o foco do teclado ao título da seção e anunciá-la.

#### Scenario: Ligar o Foco no meio da leitura
- **WHEN** o usuário está lendo a seção "Fluxo" no documento contínuo e liga o Foco
- **THEN** só a seção "Fluxo" aparece, com "2 de 3" e os botões anterior e próxima

#### Scenario: Desligar o Foco mantém o lugar
- **WHEN** o Foco está na seção "Detalhes" e o usuário o desliga
- **THEN** o documento contínuo aparece rolado até "Detalhes", e não no topo

#### Scenario: Teclado no Foco
- **WHEN** o Foco está ligado e o usuário pressiona a seta para a direita fora de um campo de texto
- **THEN** o leitor vai para a próxima seção e atualiza a URL

### Requirement: Uma posição de leitura
O leitor SHALL manter uma única posição de leitura: a seção atual. No documento contínuo, SHALL acompanhá-la durante a rolagem; no Foco, ela é a seção exibida. A posição SHALL ficar na URL (`#c=<id>&secao=<id>`, com `&foco=1` quando o Foco está ligado), atualizada sem criar entradas no histórico a cada rolagem, e abrir essa URL SHALL restaurar a mesma seção e o mesmo estado do Foco. O documento SHALL poder declarar o Foco inicial em `apresentacao: {foco: true}`; a URL válida prevalece. Seção inválida usa a primeira.

#### Scenario: Link compartilhado
- **WHEN** alguém abre `#c=fluxo-de-saque&secao=validacao&foco=1`
- **THEN** o leitor mostra a seção `validacao` com o Foco ligado

#### Scenario: Rolar atualiza a posição
- **WHEN** o usuário rola o documento contínuo até a seção "Detalhes"
- **THEN** a barra mostra "Detalhes", a URL passa a ter `secao=detalhes` e o histórico do navegador não ganha uma entrada por seção

### Requirement: Progresso e continuar de onde parou
O leitor SHALL marcar como lida uma seção que ficou visível como atual por pelo menos 2 segundos ou cujo fim foi alcançado, e SHALL lembrar, só no navegador e por canvas, as seções lidas e a última seção. Ao abrir um canvas sem `secao` na URL, se a última seção lembrada não for a primeira, a barra do índice SHALL oferecer "Continuar em <seção>", que leva até ela; a oferta some ao ser usada ou ao começar a rolar. Sem armazenamento disponível, a leitura SHALL funcionar sem progresso.

#### Scenario: Reabrir um canvas
- **WHEN** o usuário leu até a seção "Detalhes", fechou o canvas e o abre de novo sem `secao` na URL
- **THEN** a barra oferece "Continuar em Detalhes", e o índice mostra as seções anteriores como lidas

### Requirement: Perfis legados convertidos
URLs e documentos com o antigo `perfil` SHALL continuar funcionando: `perfil=guiado` SHALL ser tratado como Foco ligado, `perfil=visao-geral` SHALL abrir o índice expandido e `perfil=explorar` SHALL ser a leitura normal. Ao ler um `perfil` na URL, o leitor SHALL reescrevê-la na forma nova sem criar entrada no histórico. Em `apresentacao`, o validador SHALL aceitar `perfil` como legado (com a mesma conversão) e emitir um aviso de qualidade sugerindo `foco`; enviar `perfil` e `foco` juntos MUST ser recusado.

#### Scenario: Link antigo do modo guiado
- **WHEN** alguém abre `#c=fluxo-de-saque&perfil=guiado&secao=validacao`
- **THEN** o leitor mostra `validacao` com o Foco ligado e a URL passa a ser `#c=fluxo-de-saque&secao=validacao&foco=1`

#### Scenario: Documento com perfil legado
- **WHEN** um canvas é gravado com `apresentacao: {perfil: "guiado"}`
- **THEN** a gravação é aceita com um aviso sugerindo `apresentacao: {foco: true}`, e o leitor abre com o Foco ligado

## MODIFIED Requirements

### Requirement: Atualização ao vivo
Enquanto a página está aberta, o leitor SHALL verificar periodicamente (no máximo a cada 3 s, só com a aba visível) se a revisão do canvas mudou e, se mudou, renderizar a nova versão preservando a seção atual, o estado do Foco, o índice expandido ou recolhido e a posição de rolagem quando possível, e anunciar a mudança.

#### Scenario: Outro agente atualiza o canvas
- **WHEN** um agente grava a revisão 5 enquanto a revisão 4 está aberta com o Foco ligado na seção "Fluxo"
- **THEN** em até 3 s a página mostra a revisão 5, ainda com o Foco ligado na seção "Fluxo"

## REMOVED Requirements

### Requirement: Modos de leitura
**Reason**: Os três modos (Guiado, Explorar e Visão geral) funcionavam como telas desconectadas: trocar de modo perdia a posição, a Visão geral não levava ao lugar certo e não havia progresso. Foram substituídos por uma leitura única com índice e Foco.
**Migration**: Guiado → Foco ligado (`foco=1` na URL, `apresentacao.foco: true` na DSL); Explorar → leitura normal; Visão geral → índice expandido. URLs e documentos com `perfil` continuam aceitos e são convertidos (ver "Perfis legados convertidos").
