## ADDED Requirements

### Requirement: Instantâneos de revisões
Ao gravar uma nova revisão de um canvas, o sistema SHALL guardar o documento completo da revisão anterior em `canvas/.revisoes/<id>/<revisao>.json`, mantendo no máximo as 10 revisões anteriores mais recentes. A gravação do instantâneo MUST ocorrer sob a mesma trava da atualização. Remover o canvas MUST remover os instantâneos dele. O servidor local SHALL listar as revisões disponíveis e servir cada instantâneo por rotas só leitura.

#### Scenario: Revisão guardada
- **WHEN** um agente atualiza o canvas `carteira-saque` da revisão 4 para a 5
- **THEN** existe `canvas/.revisoes/carteira-saque/4.json` com o conteúdo da revisão 4

#### Scenario: Limite de instantâneos
- **WHEN** o canvas chega à revisão 15
- **THEN** só existem os instantâneos das revisões 5 a 14

### Requirement: Diff estrutural entre revisões
O sistema SHALL comparar duas revisões de um canvas (padrão: a atual e a anterior) e devolver as diferenças por seção e por bloco, identificados pelo `id`: `adicionados`, `removidos`, `movidos` e `alterados`; para cada bloco alterado, os campos que mudaram e, em campos de texto, os trechos inseridos e removidos por palavra; e também as mudanças em campos de topo (`titulo`, `nos`, `fontes`, `tags`, `semantica`). Uma revisão sem instantâneo disponível MUST resultar em erro que lista as revisões disponíveis.

#### Scenario: Diff da última mudança
- **WHEN** o agente pede `kg canvas diff carteira-saque --json`
- **THEN** recebe as seções e blocos alterados entre a revisão anterior e a atual, com os trechos de texto inseridos e removidos

#### Scenario: Revisão antiga demais
- **WHEN** o agente pede o diff da revisão 2 de um canvas que só guarda a partir da 5
- **THEN** a operação falha e lista as revisões disponíveis

### Requirement: Diff no conflito de revisão
O erro `CANVAS_REVISAO_CONFLITANTE` SHALL incluir o resumo do diff entre a revisão informada pelo agente (quando houver instantâneo dela) e a atual: blocos e seções que outro agente adicionou, removeu ou alterou, e os autores das revisões intermediárias.

#### Scenario: Dois agentes no mesmo canvas
- **WHEN** um agente envia uma atualização com revisão 6 e a atual é 7, gravada por outro agente que alterou a seção `riscos`
- **THEN** o erro informa que a seção `riscos` foi alterada na revisão 7 e por quem
