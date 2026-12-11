## ADDED Requirements

### Requirement: Exportação estática por escopo
O leitor SHALL oferecer um menu "Exportar" com escopo (`documento` ou `secao` atual; o escopo `bloco` é o da ação "Exportar imagem" do próprio bloco) e formatos `html` (página autocontida, legível sem JavaScript, com o CSS do tema atual), `svg` (o mesmo conteúdo como imagem vetorial), `png` (rasterizado em escala 2 com o fundo do tema) e `md` (o Markdown gerado pelo kg para o mesmo escopo; não existe Markdown por bloco, e o pedido é recusado com erro anunciado). Num documento sem seções, o escopo `secao` equivale ao documento. Todo formato MUST remover os controles de leitura (índice, Foco, barras de diagrama e roteiro), abrir seções, abas e sanfonas escondidas e trocar links internos por texto. O nome do arquivo MUST derivar do título do canvas, da seção ou do bloco. Uma falha de exportação MUST ser anunciada sem interromper a leitura.

#### Scenario: PNG de uma seção
- **WHEN** a pessoa escolhe escopo `secao` e formato `png` na seção "Fluxo do saque"
- **THEN** o leitor baixa `carteira-saque-fluxo-do-saque.png` com a seção renderizada no tema atual, sem controles

#### Scenario: Markdown do documento
- **WHEN** a pessoa escolhe formato `md` e escopo `documento`
- **THEN** o arquivo baixado é igual ao que `kg canvas exportar <id> --formato md` devolve

### Requirement: Imagem de um bloco visual
Cada bloco visual (diagrama, padrão visual, gráfico estatístico e recorte do grafo) SHALL ter a ação "Exportar imagem", com os formatos `png` e `svg`, que exporta só aquele bloco, com título e legenda, no estado inicial (sem passo de roteiro aplicado).

#### Scenario: Diagrama para o Slack
- **WHEN** a pessoa usa "Exportar imagem" → PNG num diagrama
- **THEN** recebe um PNG só do diagrama, com título, no tema atual

### Requirement: Impressão e PDF
O leitor SHALL ter a ação "Imprimir / PDF", que usa uma folha de estilo de impressão: todas as seções abertas em ordem, sem controles, sem fundo escuro (tema claro equivalente), com quebra de página antes de cada seção e URLs das fontes visíveis.

#### Scenario: Salvar em PDF
- **WHEN** a pessoa aciona "Imprimir / PDF" com um tema escuro ativo
- **THEN** a pré-visualização mostra o documento inteiro em fundo claro, uma seção por página, sem controles
