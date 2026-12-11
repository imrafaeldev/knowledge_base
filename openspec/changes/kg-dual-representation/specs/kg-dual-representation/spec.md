## ADDED Requirements

### Requirement: Contrato TOON determinístico
Cada Change SHALL possuir change.toon válido, estruturado, versionado e com referências estáveis. O codec MUST preservar tipos, ordem semântica e caracteres Unicode em round-trip e recusar dados ambíguos ou inválidos.

#### Scenario: Round-trip
- **WHEN** uma Change contém arrays, textos multilinha e caracteres portugueses
- **THEN** serializar, ler e serializar preserva o conteúdo e produz a mesma representação canônica

#### Scenario: TOON inválido
- **WHEN** o agente envia um documento truncado ou campos obrigatórios ausentes
- **THEN** nenhuma revisão é publicada e a resposta indica os caminhos inválidos

### Requirement: Canvas vinculado à revisão
Cada Change SHALL possuir canvas.json renderizável, com revisão/hash normativo e referências aos itens. O sistema MUST validar cobertura dos requisitos, cenários, deltas e tarefas, e resolver dados normativos pela fonte canônica.

#### Scenario: Revisão alterada
- **WHEN** o TOON muda e o Canvas ainda cita a revisão anterior
- **THEN** a apresentação é marcada desatualizada e a aprovação fica bloqueada até a regeneração

#### Scenario: Requisito omitido
- **WHEN** um Canvas não cobre um cenário obrigatório
- **THEN** a validação aponta seu ID e recusa a publicação como apresentação completa

### Requirement: Publicação coerente
O sistema SHALL publicar as duas representações de uma revisão como unidade lógica, com histórico recuperável e controle de concorrência. O MCP MUST oferecer leitura compacta por seção ou IDs, e o visualizador MUST navegar pela mesma revisão.

#### Scenario: Escrita concorrente
- **WHEN** dois agentes tentam publicar revisões a partir da mesma base
- **THEN** uma escrita conflitante é recusada com revisão atual e diff

#### Scenario: Visualização
- **WHEN** o usuário abre uma Change
- **THEN** vê o delta, os cenários, as decisões e o progresso vinculados aos itens de máquina
