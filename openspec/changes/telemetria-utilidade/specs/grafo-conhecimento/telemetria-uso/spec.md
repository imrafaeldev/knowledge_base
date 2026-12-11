## Purpose

Medir, localmente, quais itens do kg os agentes consultam e usam e o que procuram sem achar, para dirigir a manutenção e a poda ao que importa.

## ADDED Requirements

### Requirement: Registro local de uso
Cada operação de leitura SHALL incrementar, por item e por dia, os contadores `devolvido` (item presente em resultados de busca, contexto ou vizinhança), `lido` (item mostrado, ou canvas e seção obtidos) e, na mesma sessão, `usado` quando um item lido é depois alvo de uma aresta, citado por um canvas gravado ou revalidado. O registro MUST ficar num arquivo local do projeto fora do versionamento, MUST guardar só ids, datas e contagens, MUST manter no máximo 180 dias e MUST NOT ser feito quando `KG_TELEMETRIA=0`. Falha ao gravar o registro MUST NOT afetar a operação principal.

#### Scenario: Leitura seguida de uso
- **WHEN** numa sessão o agente lê `regra-negocio:limite-diario-de-saque` e depois cria uma aresta para ela
- **THEN** o registro do dia soma 1 em `lido` e 1 em `usado` para esse nó

#### Scenario: Telemetria desligada
- **WHEN** `KG_TELEMETRIA=0` está definido
- **THEN** nenhuma leitura altera o arquivo de uso

### Requirement: Avaliação explícita de utilidade
O sistema SHALL registrar avaliações de um item (`util`, `inutil` ou `enganoso`) com motivo de até 280 caracteres, autor e sessão. A avaliação MUST NOT alterar o item; para `enganoso`, a resposta MUST orientar a revalidação do item na fonte, com o comando correspondente.

#### Scenario: Fato enganoso
- **WHEN** o agente marca um nó como `enganoso` com o motivo "o limite mudou para 3 saques por dia"
- **THEN** a avaliação é registrada, o nó não muda e a resposta orienta `kg_revalidar` com resultado `alterado` após conferir a fonte

### Requirement: Lacunas de busca
Toda busca de agente cujo resultado tenha `termosAusentes` ou nenhum resultado SHALL incrementar, por termo normalizado, o contador de lacunas do dia. A consulta inteira MUST NOT ser gravada.

#### Scenario: Termo procurado e inexistente
- **WHEN** três sessões buscam "chargeback" sem resultado na mesma semana
- **THEN** "chargeback" aparece em `lacunasFrequentes` de `kg saude` com contagem 3

### Requirement: Uso na manutenção e no ranking
`kg_pendentes` SHALL ordenar os itens de mesma prioridade pelos usos nos últimos 30 dias, do maior para o menor. O relatório de saúde SHALL incluir `maisUsados`, `nuncaConsultados` (itens não obsoletos sem leitura nos últimos 90 dias), `candidatosObsolescencia` (vencidos há mais de 90 dias, sem leitura no período e com no máximo uma aresta) e `lacunasFrequentes`. Quando `busca.reforcoUso` do schema for maior que zero, a busca dos agentes SHALL somar ao escore de cada resultado esse fator multiplicado pelo logaritmo de 1 mais os usos dos últimos 30 dias; com o fator ausente ou zero, o ranking MUST ser idêntico ao atual.

#### Scenario: Pendências priorizadas pelo uso
- **WHEN** dois nós suspeitos têm o mesmo atraso e um foi usado 12 vezes no mês e o outro nenhuma
- **THEN** o mais usado aparece primeiro em `kg_pendentes`

#### Scenario: Candidatos a obsolescência
- **WHEN** um nó `pesquisa` está vencido há 120 dias, não foi lido nos últimos 90 e tem uma aresta
- **THEN** ele aparece em `candidatosObsolescencia`
