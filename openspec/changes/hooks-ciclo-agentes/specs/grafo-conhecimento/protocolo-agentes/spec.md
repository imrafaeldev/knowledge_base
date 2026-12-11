## ADDED Requirements

### Requirement: Briefing no início da sessão
Nos hosts suportados (Claude Code, Codex e opencode), o sistema SHALL entregar ao agente, no início de cada sessão principal e após cada compactação de contexto, um briefing de no máximo 15 linhas com: o projeto ativo; até 3 tarefas com atividade nos últimos 7 dias; a contagem e até 5 ids de itens `suspeito` ou `vencido` cujas fontes citam o repositório do diretório atual; e o lembrete do fluxo (consultar antes de explorar, confirmar na fonte o que estiver vencido ou suspeito, registrar ao final). No Claude Code e no Codex, o briefing MUST ser entregue pelo hook de início de sessão (origens `startup`, `resume`, `clear` e `compact`). No opencode, MUST ser acrescentado ao prompt de sistema das requisições da sessão e recalculado após cada compactação. Se o kg não estiver acessível, o briefing MUST ser omitido sem impedir a sessão.

#### Scenario: Sessão do Codex no repositório da wallet
- **WHEN** uma sessão do Codex começa em `enginex-projects/enginex-wallet`
- **THEN** o agente recebe como contexto de desenvolvedor o briefing com o projeto `enginex`, as tarefas recentes e os itens suspeitos ou vencidos com fonte em `enginex-wallet`

#### Scenario: opencode depois da compactação
- **WHEN** uma sessão do opencode é compactada
- **THEN** as requisições seguintes da sessão voltam a levar o briefing atualizado no prompt de sistema

#### Scenario: kg indisponível
- **WHEN** o repositório do kg não é encontrado ao iniciar a sessão
- **THEN** nenhum briefing é entregue e a sessão começa normalmente

### Requirement: Registro de edição na sessão
O sistema SHALL marcar, no estado da sessão, que ela alterou arquivos sempre que uma ferramenta de edição terminar: no Claude Code, `Edit`, `Write`, `MultiEdit` e `NotebookEdit`; no Codex, `apply_patch` (matchers `Edit` e `Write`); no opencode, as ferramentas de edição, escrita e patch. A marcação MUST ser feita por hook ou evento pós-ferramenta, sem depender do formato do transcript, e MUST NOT atrasar nem alterar o resultado da ferramenta.

#### Scenario: Patch no Codex
- **WHEN** o Codex aplica um `apply_patch` numa sessão
- **THEN** o estado dessa sessão passa a indicar que houve edição, e o resultado do patch chega ao agente sem mudança

### Requirement: Cobrança de registro na parada
Quando a sessão principal termina um turno, o sistema SHALL verificar se ela alterou arquivos e se, desde o início da sessão, o agente gravou algo no kg (nó, aresta, revalidação ou canvas) ou declarou que não há nada a registrar. Se alterou arquivos sem nenhuma das duas coisas, o agente MUST receber, uma única vez por sessão, uma instrução para registrar o conhecimento não trivial (com fonte e ligado a um nó existente) ou chamar `kg_nada_a_registrar` com o motivo. No Claude Code e no Codex, a instrução MUST ser entregue bloqueando a parada (`decision: "block"` com o motivo, em JSON). No opencode, MUST ser enviada como nova mensagem da sessão quando ela fica ociosa. A cobrança MUST NOT ocorrer em subagentes ou sessões filhas, MUST NOT se repetir depois da primeira vez na sessão (nem quando o host indica que o turno já foi continuado por um hook de parada) e MUST ser omitida se a verificação falhar.

#### Scenario: Claude Code editou sem registrar
- **WHEN** a sessão editou dois arquivos, não gravou nada no kg, e o agente tenta encerrar
- **THEN** a parada é bloqueada com a instrução de registrar ou declarar que não há nada a registrar

#### Scenario: opencode ocioso depois de editar
- **WHEN** uma sessão principal do opencode editou um arquivo, não gravou no kg e fica ociosa
- **THEN** o plugin envia à sessão a mensagem com a instrução, e o agente retoma o trabalho

#### Scenario: Codex, segunda parada
- **WHEN** o Codex já continuou o turno uma vez por causa da cobrança e o agente tenta parar de novo sem registrar
- **THEN** a parada segue

#### Scenario: Sessão só de leitura
- **WHEN** a sessão só leu arquivos e respondeu perguntas
- **THEN** a parada segue sem cobrança em qualquer host

### Requirement: Declaração de nada a registrar
O sistema SHALL oferecer `kg_nada_a_registrar` com um `motivo` obrigatório (até 280 caracteres), que registra autor, host, sessão, instante e motivo num arquivo append-only do projeto, sem alterar o grafo, e satisfaz a cobrança de parada daquela sessão.

#### Scenario: Ajuste trivial
- **WHEN** o agente corrigiu um erro de digitação e chama `kg_nada_a_registrar` com o motivo "correção de digitação sem conhecimento novo"
- **THEN** o registro é gravado e a próxima parada segue sem cobrança
