# conhecimento-canvas/documentacao-profunda Specification

## Purpose
Organiza explicações longas como coleções de canvases (um índice e páginas em três níveis de profundidade), com etapas registradas, alegações qualificadas por evidência e uma revisão auditável que se desatualiza quando a coleção ou suas fontes mudam.

## Requirements

### Requirement: Índice da coleção
Um canvas com `documentacao.papel: "indice"` (e `versao: 1`) SHALL conter `estado` (`rascunho` ou `revisado`), `pedido` (`resumo`, `publico`, `escopo`, `perguntas` com `id` e `texto`), `etapas`, `fontes`, `alegacoes`, `conceitos`, `capitulos`, `paginas`, `ligacoes`, `cobertura` e `revisao`. As `etapas` MUST ser exatamente as 7 etapas `descoberta`, `pesquisa`, `modelagem`, `narrativa`, `visual`, `composicao` e `revisao`, cada uma com `estado` (`pendente`, `concluida` ou `bloqueada`), `resumo` e `lacunas`. Cada página do plano tem `id`, `canvas` (id do canvas da página), `capitulo`, `nivel` (1, 2 ou 3), `titulo` e `objetivo`. Os ids de cada coleção MUST ser únicos, e capítulos, conceitos, alegações e perguntas citados MUST existir.

#### Scenario: Etapa faltando
- **WHEN** o índice declara só 6 etapas
- **THEN** a validação falha com a dica listando as 7 etapas exigidas

### Requirement: Fontes e alegações qualificadas
As fontes do índice (`id`, `fonte` no formato de fontes do kg, `examinada`) SHALL ter o hash e o commit calculados pelo kg na gravação, como as fontes dos nós. Cada alegação tem `id`, `texto`, `natureza` (`observada`, `inferida`, `incerta` ou `hipotetica`), `fontes` (ids), `base` (ids de outras alegações), `nos` (ids do grafo), `justificativa?`, `lacuna?` e `destinos` (onde é usada). Uma alegação `observada` MUST citar ao menos uma fonte examinada ou um nó do grafo; uma `inferida` MUST ter `base` ou `justificativa`; `incerta` e `hipotetica` MUST ter `lacuna` ou `justificativa`. Os nós citados MUST existir no grafo.

#### Scenario: Observação sem evidência
- **WHEN** uma alegação `observada` não cita fonte examinada nem nó do grafo
- **THEN** a validação falha no caminho da alegação, com a dica para rebaixar a natureza ou citar a evidência

### Requirement: Páginas da coleção
Um canvas com `documentacao.papel: "pagina"` SHALL ter `indice` (id do canvas índice), `pagina` (id da página no plano) e `nivel` (1, 2 ou 3). Os destinos de ligações, cobertura e alegações são `{pagina, secao?, bloco?}` ou `{indice: true, secao?, bloco?}`, sem caminhos, portas ou projetos.

#### Scenario: Página órfã
- **WHEN** uma página aponta para um índice que não existe
- **THEN** a gravação falha com `DSL_REFERENCIA_INVALIDA` no caminho `documentacao.indice`

### Requirement: Revisão auditável
O índice MUST ser criado como `rascunho`. Uma atualização que envie `estado: "revisado"` SHALL ser aceita somente quando: as 7 etapas estão `concluida`; as verificações `estrutural`, `tecnica`, `editorial` e `navegador` estão `aprovada`; nenhum achado `bloqueante` está `aberto`; todas as páginas do plano existem, são canvases de papel `pagina` que apontam para o índice com o mesmo id de página e o mesmo nível; e há ao menos uma página de cada nível. Ao aceitar, o kg SHALL registrar `revisadoEm`, a revisão do índice e a revisão de cada página. Do contrário, a atualização falha com `DEEP_REVISAO_INCOMPLETA` e a lista do que falta.

#### Scenario: Revisar sem inspeção no navegador
- **WHEN** a verificação `navegador` está `nao-executada` e o agente tenta marcar o índice como revisado
- **THEN** a atualização falha com `DEEP_REVISAO_INCOMPLETA`, o índice continua `rascunho` e a mensagem cita a verificação faltante

### Requirement: Estado efetivo da coleção
O sistema SHALL calcular o estado efetivo do índice: `rascunho`; `revisado`, quando o índice e todas as páginas continuam nas revisões registradas e nenhum deles está desatualizado; ou `revisao-desatualizada`, quando o índice ou alguma página mudou de revisão depois da revisão, alguma página sumiu, ou o índice ou uma página está `desatualizado` pelas fontes ou nós. O estado efetivo SHALL aparecer na listagem, no índice servido ao leitor e em `kg canvas deep`.

#### Scenario: Página editada depois da revisão
- **WHEN** o índice foi revisado com a página N2 na revisão 3 e um agente grava a revisão 4 da página
- **THEN** o estado efetivo do índice passa a `revisao-desatualizada`

### Requirement: Relatório de andamento
`kg canvas deep <indice>` SHALL mostrar as etapas com estado e lacunas, as páginas por nível (com as que faltam criar), a cobertura das perguntas (com lacunas), os achados abertos, as alegações por natureza e, quando aplicável, o que falta para revisar. Com `--json`, devolve os mesmos dados estruturados.

#### Scenario: Coleção em andamento
- **WHEN** o índice planeja 3 páginas e só 2 existem
- **THEN** o relatório lista a página faltante e informa que a revisão ainda não é possível

### Requirement: Navegação no leitor
O leitor SHALL exibir o índice com o pedido, o selo do estado efetivo, os capítulos com suas páginas agrupadas por nível (N1 fundamentos, N2 funcionamento, N3 implementação), a cobertura das perguntas e as alegações com a natureza em texto. Numa página, SHALL exibir a trilha índice › capítulo › página, o nível, anterior e próxima (na ordem do plano), os links "aprofundar" e "fundamentos" a partir das ligações e, em cada seção, um painel recolhível com as alegações destinadas a ela, suas naturezas e fontes. Os modos de leitura continuam independentes do nível.

#### Scenario: Ir para o nível mais profundo
- **WHEN** uma página N1 tem uma ligação `aprofundar` para uma página N2
- **THEN** a página N1 mostra o link "Aprofundar" que abre a página N2
