## Purpose

Entregar ao agente, numa única chamada e dentro de um orçamento de contexto, o conhecimento do kg relevante para a tarefa que ele vai fazer, incluindo o que precisa ser confirmado e o que não existe.

## ADDED Requirements

### Requirement: Pacote de contexto
O sistema SHALL montar um pacote a partir de `consulta`, `arquivos` e `tarefa` (ao menos um obrigatório) com: `nos` (id, tipo, título, resumo, status efetivo, domínio e a fonte principal), `relacoes` (arestas entre os nós do pacote e para vizinhos diretos, com tipo e descrição), `secoes` (seções de canvas que casam, com trecho e link), `atencao`, `lacunas` e `omitidos`. Cada nó traz `motivo` (por que entrou: `consulta`, `arquivo`, `diretorio`, `tarefa`, `citado no canvas X` ou `vizinho de X`). Antes de buscar, o sistema MUST remover da consulta artigos, preposições e conjunções comuns (PT/EN) e MUST NOT descartar nós que cobrem só parte dos termos: o ranking usa a pontuação da busca ponderada por termos cobertos ÷ termos. Um candidato só da consulta MUST cobrir ao menos metade dos termos (arredondando para cima; com 1 ou 2 termos basta 1) e ter pontuação normalizada de pelo menos 0.2 da maior; os demais MUST NOT entrar no pacote nem em `omitidos`, e são apenas contados em `abaixoDaRelevancia`. O orçamento é um teto, não uma meta. Os candidatos MUST vir da busca unificada pela consulta, dos nós cujas fontes citam um dos arquivos (o próprio arquivo, o diretório que o contém ou, quando o argumento é um diretório, um arquivo dentro dele), dos nós da tarefa, dos nós citados pelos canvases mais bem ranqueados e da vizinhança direta dos nós mais relevantes, combinados num único ranking (pesos no design). `arquivos` informado como caminho absoluto fora do workspace MUST ser ignorado na correspondência e listado em `lacunas.foraDoWorkspace`. Nós obsoletos MUST ficar de fora. O pacote MUST ser determinístico para a mesma entrada e o mesmo grafo.

#### Scenario: Começar uma tarefa sobre saque
- **WHEN** o agente pede `kg_contexto` com `consulta: "limite de saque por jogador"` e `arquivos: ["enginex-wallet/internal/withdraw/service.go"]`
- **THEN** recebe os nós de saque e limite, as relações com descrição, as seções de canvas sobre saque e, em `atencao`, os itens do pacote vencidos ou suspeitos

#### Scenario: Entrada vazia
- **WHEN** nenhum de `consulta`, `arquivos` e `tarefa` é informado
- **THEN** a operação falha e explica que ao menos um é necessário

### Requirement: Orçamento de contexto
O pacote SHALL respeitar `orcamento` (tokens estimados como caracteres divididos por 4; padrão 3000; mínimo 500; máximo 20000; valores fora da faixa são ajustados ao limite e o valor efetivo vai em `orcamento`; valor não numérico é erro). `relacoes` contém só as arestas entre nós incluídos no pacote, e cada relação conta no orçamento. O preenchimento MUST seguir a ordem de relevância e, ao atingir o limite, os itens restantes MUST ir para `omitidos` (`id`, `natureza` e título curto; no máximo 60, com `omitidosNaoListados` para o resto). Nós gerados por extração de código (tag `extraido`) valem metade no ranking e no máximo 5 entram; os demais são só contados em `extraidosOmitidos`. `atencao` e `lacunas` MUST ser incluídos sempre, fora do orçamento (por isso `atencao` é compacta, ver abaixo). A resposta MUST informar `tokensEstimados`.

#### Scenario: Orçamento pequeno
- **WHEN** o agente pede o pacote com `orcamento: 500` para uma consulta que casa com 40 nós
- **THEN** a resposta tem `tokensEstimados` ≤ 500 sem contar `atencao` e `lacunas`, e os nós que não couberam aparecem em `omitidos`

### Requirement: Atenção e lacunas
`atencao` SHALL listar os nós do pacote com status efetivo `vencido` ou `suspeito` (com `id`, `status` e as divergências, inclusive `dependencia: X` de suspeita propagada; a fonte já está em `nos`), as arestas do pacote só quando `suspeito`, e os canvases do pacote com nós citados suspeitos (cada nó com a fonte a conferir). Suspeitos vêm antes de vencidos e a lista tem no máximo 15 itens; o excedente é informado em `atencaoNaoListados`. `lacunas` SHALL listar os termos da consulta sem ocorrência no kg e os arquivos informados que nenhuma fonte cita.

#### Scenario: Arquivo sem conhecimento
- **WHEN** um dos arquivos informados não é citado por nenhuma fonte
- **THEN** ele aparece em `lacunas.arquivos`, indicando que o agente deve registrar o que aprender sobre ele
