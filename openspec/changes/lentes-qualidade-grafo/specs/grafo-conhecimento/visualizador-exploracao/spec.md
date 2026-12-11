## ADDED Requirements

### Requirement: Lentes de qualidade
O visualizador SHALL oferecer um seletor de lente que define o que a cor dos nós representa: `tipo` (padrão), `confianca` (status efetivo combinado ao nível de consolidação), `idade` (dias desde `validadoEm`, em faixas 0–7, 8–30, 31–90 e mais de 90), `procedencia` (proporção de fontes `codigo`/`doc` entre as fontes do nó), `autor` (último agente que criou ou atualizou o nó, ou "desconhecido") e `cobertura` (nó sem domínio, sem apelidos, sem canvas que o cite ou sem arestas). Trocar de lente MUST NOT alterar layout, filtros, seleção ou dados. Nas lentes `confianca`, `idade` e `cobertura`, as faixas de risco MUST ter um sinal além da cor (contorno ou marca). As cores MUST vir do tema ativo e manter contraste nos temas claros e escuros.

#### Scenario: Ver onde o conhecimento está velho
- **WHEN** a pessoa escolhe a lente `idade`
- **THEN** os nós passam a ser coloridos pela faixa de dias desde a validação, os de mais de 90 dias ganham contorno de destaque, e as posições não mudam

#### Scenario: Autor ausente
- **WHEN** a lente `autor` está ativa e um nó não tem autor registrado
- **THEN** o nó aparece na faixa "desconhecido"

### Requirement: Legenda e filtro da lente
A legenda SHALL descrever a lente ativa, com as faixas e a contagem de nós visíveis em cada uma. Clicar numa faixa MUST filtrar a visão para os nós dela, e o filtro MUST aparecer entre os filtros ativos, com limpeza rápida. O painel de detalhes MUST mostrar o valor da lente para o nó selecionado. A lente e o filtro de faixa MUST ficar no estado da URL.

#### Scenario: Filtrar os suspeitos
- **WHEN** a pessoa está na lente `confianca` e clica na faixa "suspeito"
- **THEN** só os nós suspeitos ficam visíveis, o filtro aparece entre os ativos, e a URL registra lente e faixa

#### Scenario: Compartilhar a lente
- **WHEN** a pessoa abre uma URL com `lente=cobertura`
- **THEN** o visualizador abre com essa lente ativa e a legenda correspondente
