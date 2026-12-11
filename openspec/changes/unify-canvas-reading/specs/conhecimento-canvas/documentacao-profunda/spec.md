## MODIFIED Requirements

### Requirement: Navegação no leitor
O leitor SHALL exibir o índice com o pedido, o selo do estado efetivo, os capítulos com suas páginas agrupadas por nível (N1 fundamentos, N2 funcionamento, N3 implementação), a cobertura das perguntas e as alegações com a natureza em texto. Numa página, SHALL exibir a trilha índice › capítulo › página, o nível, anterior e próxima (na ordem do plano), os links "aprofundar" e "fundamentos" a partir das ligações e, em cada seção, um painel recolhível com as alegações destinadas a ela, suas naturezas e fontes. As páginas usam a mesma leitura única (índice de seções e Foco) dos demais canvases, independente do nível; a navegação entre páginas da coleção é distinta do índice de seções da página.

#### Scenario: Ir para o nível mais profundo
- **WHEN** uma página N1 tem uma ligação `aprofundar` para uma página N2
- **THEN** a página N1 mostra o link "Aprofundar" que abre a página N2

#### Scenario: Foco numa página deep
- **WHEN** o usuário liga o Foco numa página N2 com duas seções
- **THEN** a página mostra uma seção por vez, e o nível e a navegação da coleção continuam visíveis
