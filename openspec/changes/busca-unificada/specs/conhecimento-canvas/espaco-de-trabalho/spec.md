## MODIFIED Requirements

### Requirement: Busca unificada
A paleta de comandos SHALL usar a busca unificada (`grafo-conhecimento/busca`) e devolver canvases junto com os nós (seção "Canvases"). Os canvases SHALL ser encontrados também pelo conteúdo e pelas seções, e cada canvas SHALL mostrar o trecho que casou e, quando houver, a primeira seção que casou. Escolher um canvas SHALL abri-lo encaixado, já na seção que casou quando houver uma. O campo de busca do topo SHALL indicar que a paleta busca nós e canvases. Com uma consulta não vazia, a paleta SHALL oferecer como último resultado "Ver todos os resultados para “<consulta>”", que abre a página de busca.

#### Scenario: Achar canvas pela paleta
- **WHEN** o usuário abre a paleta e digita "kyc"
- **THEN** aparecem nós e canvases, e escolher um canvas o abre ao lado do grafo

#### Scenario: Achar canvas pelo conteúdo de uma seção
- **WHEN** o usuário digita um termo que só aparece no texto de uma seção de um canvas
- **THEN** o canvas aparece com o trecho dessa seção, e escolhê-lo abre o canvas encaixado nessa seção

#### Scenario: Ver todos os resultados
- **WHEN** o usuário digita "wallet" e escolhe "Ver todos os resultados para “wallet”"
- **THEN** abre a página de busca com `?q=wallet`
