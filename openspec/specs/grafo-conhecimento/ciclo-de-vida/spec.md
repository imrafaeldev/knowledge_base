# grafo-conhecimento/ciclo-de-vida Specification

## Purpose
Garante que o conhecimento do grafo não envelheça em silêncio. Cada item expira, é revalidado e ganha consolidação quando se mantém estável em revisões sucessivas, o que espaça as próximas revisões, e perde consolidação quando muda.

## Requirements

### Requirement: Metadados de ciclo de vida
Todo nó e toda aresta MUST ter um bloco `ciclo` com `criadoEm`, `validadoEm`, `proximaRevisao` (datas ISO 8601, em UTC), `nivel` (inteiro de 0 ao nível máximo), `sequenciaEstavel` (inteiro ≥ 0), `revisoes` (total de revisões), `status` e `historico`. O `status` pode ser `ativo`, `vencido`, `suspeito` ou `obsoleto`. O `historico` é uma lista com as últimas 10 revisões, cada uma com `em`, `resultado`, `por` e `nota`.

#### Scenario: Inicialização na criação
- **WHEN** um nó novo é criado
- **THEN** `nivel` = 0, `sequenciaEstavel` = 0, `revisoes` = 0, `status` = `ativo`, e `proximaRevisao` = `criadoEm` + intervalo do nível 0

### Requirement: Tabela de consolidação e intervalos
Os intervalos de revisão por nível MUST vir de `knowledge/schema.json`. O padrão é: nível 0 = 7 dias, 1 = 14, 2 = 30, 3 = 60, 4 = 120, 5 = 240 (nível máximo). O número de revisões inalteradas consecutivas necessárias para subir de nível (`revisoesParaPromover`) MUST ser configurável, com padrão 2.

#### Scenario: Configuração alterada
- **WHEN** `knowledge/schema.json` define o intervalo do nível 0 como 3 dias
- **THEN** os novos nós e as próximas revalidações no nível 0 usam 3 dias, e os prazos já agendados não são recalculados

### Requirement: Revalidação com resultado
O sistema SHALL permitir revalidar um nó ou uma aresta, informando o resultado e uma nota opcional. Toda revalidação MUST incrementar `revisoes`, definir `validadoEm` como o instante atual, recalcular o `hash` das fontes locais e acrescentar uma entrada ao `historico`. O resultado pode ser:
- `inalterado`: o conteúdo continua correto. `sequenciaEstavel` é incrementado. Se ele atingir `revisoesParaPromover` e o nível não for o máximo, o `nivel` sobe 1 e `sequenciaEstavel` volta a 0.
- `alterado`: o conteúdo foi corrigido. O `nivel` cai 2 (mínimo 0) e `sequenciaEstavel` volta a 0.
- `invalido`: o conhecimento não vale mais. O `status` passa a `obsoleto`, o item é preservado para histórico e as arestas ligadas a ele também passam a `obsoleto`.

Exceto no caso `invalido`, o `status` volta a `ativo`, e `proximaRevisao` passa a ser `validadoEm` + intervalo do nível resultante.

#### Scenario: Promoção após revisões estáveis
- **WHEN** um nó no nível 1 com `sequenciaEstavel` = 1 é revalidado como `inalterado`, com `revisoesParaPromover` = 2
- **THEN** o nó vai ao nível 2, `sequenciaEstavel` = 0, e a próxima revisão fica 30 dias depois

#### Scenario: Rebaixamento por alteração
- **WHEN** um nó no nível 4 é revalidado como `alterado`
- **THEN** o nó vai ao nível 2, e a próxima revisão fica 30 dias depois

#### Scenario: Teto de consolidação
- **WHEN** um nó no nível 5 é revalidado como `inalterado` várias vezes
- **THEN** ele permanece no nível 5, com revisões a cada 240 dias

#### Scenario: Invalidação propaga para arestas
- **WHEN** o nó `endpoint:post-wallet-withdraw` é revalidado como `invalido`
- **THEN** ele e todas as arestas que o têm como origem ou destino ficam com status `obsoleto`

### Requirement: Expiração por prazo
O sistema SHALL considerar vencido todo item `ativo` cuja `proximaRevisao` seja anterior ao instante atual. As leituras (busca, vizinhança, detalhe) MUST sinalizar esses itens como vencidos, sem esconder o conteúdo. O comando de manutenção MUST persistir o status `vencido` nesses itens.

#### Scenario: Leitura de item vencido
- **WHEN** um agente consulta um nó cuja `proximaRevisao` passou
- **THEN** o resultado mostra o conteúdo com `vencido: true` e a recomendação de revalidar antes de confiar nele

### Requirement: Detecção de mudança nas fontes
O sistema SHALL oferecer uma verificação que recalcula o hash de todas as fontes locais e compara com o hash gravado. Um item com alguma fonte alterada ou removida MUST passar ao status `suspeito`, com `proximaRevisao` igual ao instante atual. O nível de consolidação e a sequência estável são preservados até a revalidação.

#### Scenario: Arquivo de código alterado
- **WHEN** `internal/withdraw/service.go` do `enginex-wallet` muda depois do registro do nó que o cita
- **THEN** a verificação marca o nó como `suspeito` e lista a fonte divergente

#### Scenario: Repo não clonado
- **WHEN** a fonte aponta para um repo de `enginex-projects/` ausente na máquina
- **THEN** a verificação não altera o status do item e reporta a fonte como "indisponível"

### Requirement: Fila de revisão priorizada
O sistema SHALL listar os itens pendentes de revisão (`suspeito`, `vencido` ou com `proximaRevisao` dentro de uma janela opcional), ordenados por: `suspeito` primeiro, depois maior atraso e, por fim, menor nível de consolidação. A listagem SHALL aceitar filtros por tipo, tag e repo, e um limite de itens.

#### Scenario: Agente pede pendências do repo em que vai trabalhar
- **WHEN** o agente lista as pendências com filtro `repo=enginex-wallet` e limite 5
- **THEN** recebe até 5 itens ligados a fontes do `enginex-wallet`, na ordem de prioridade definida

### Requirement: Relatório de saúde
O sistema SHALL emitir um resumo com totais por status, por nível de consolidação e por tipo, a quantidade de itens vencidos e suspeitos, e a idade média desde a última validação.

#### Scenario: Resumo do grafo
- **WHEN** o comando de saúde é executado
- **THEN** a saída mostra a contagem por status e por nível, sem erro, mesmo com o grafo vazio
