# conhecimento-canvas/integracao-agentes Specification

## Purpose
Coloca o grafo e os canvases do kg a uma chamada de ferramenta de qualquer agente compatível com MCP, com as mesmas validações da CLI, autoria por agente e instalação reversível em cada host.

## Requirements

### Requirement: Servidor MCP por stdio
`kg mcp` SHALL implementar um servidor MCP pelo transporte stdio (mensagens JSON-RPC 2.0 delimitadas por linha), respondendo a `initialize` (com `serverInfo` e a capacidade `tools`), `ping`, `tools/list` e `tools/call`, e aceitando a notificação `notifications/initialized`. Métodos desconhecidos MUST responder com o erro JSON-RPC `-32601`; JSON inválido, com `-32700`. O servidor MUST NOT escrever nada no stdout que não seja uma mensagem do protocolo, e MUST continuar operando depois de um erro de ferramenta.

#### Scenario: Inicialização
- **WHEN** o host envia `initialize` e depois `tools/list`
- **THEN** o servidor responde com a versão do protocolo, `serverInfo.name` igual a `kg` e a lista de ferramentas com `name`, `description` e `inputSchema`

#### Scenario: Método desconhecido
- **WHEN** o host envia o método `resources/list`
- **THEN** o servidor responde com o erro `-32601` e continua aceitando novas mensagens

### Requirement: Ferramentas do grafo e dos canvases
O servidor SHALL oferecer `kg_buscar`, `kg_mostrar`, `kg_vizinhos`, `kg_pendentes`, `kg_saude`, `kg_adicionar_no`, `kg_atualizar_no`, `kg_ligar`, `kg_revalidar`, `canvas_criar`, `canvas_obter`, `canvas_atualizar`, `canvas_listar`, `canvas_buscar`, `canvas_remover`, `canvas_validar`, `canvas_deep` e `canvas_abrir`. Cada ferramenta MUST aplicar as mesmas validações, a mesma trava e a mesma escrita atômica da CLI, e devolver no conteúdo de texto o mesmo JSON que o comando equivalente com `--json`. Um erro de validação SHALL voltar como resultado com `isError: true` e um JSON com `codigo`, `mensagem`, `caminho` e `dica`, sem derrubar o servidor.

#### Scenario: Canvas criado pelo MCP e lido pela CLI
- **WHEN** um agente cria um canvas com `canvas_criar` e outro roda `kg canvas mostrar <id> --json`
- **THEN** o documento e a revisão são os mesmos

#### Scenario: Conflito de revisão pelo MCP
- **WHEN** `canvas_atualizar` é chamado com uma revisão desatualizada
- **THEN** o resultado tem `isError: true` e o código `CANVAS_REVISAO_CONFLITANTE`

### Requirement: Autoria por agente
O servidor SHALL atribuir as escritas ao agente informado no argumento `por` da ferramenta ou, na falta dele, à variável `KG_AGENTE` do processo. A instalação SHALL registrar o servidor de cada host com `KG_AGENTE` igual ao nome do host (`claude`, `codex`, `cursor` ou `opencode`).

#### Scenario: Histórico mostra o agente
- **WHEN** o servidor registrado para o Codex cria um canvas
- **THEN** o canvas tem `criadoPor: "codex"`

### Requirement: Abrir um canvas sem abrir o navegador
`canvas_abrir` SHALL verificar se há um visualizador do kg respondendo em `127.0.0.1` na porta pedida (padrão 8765) e, se não houver, iniciá-lo em segundo plano escutando só em `127.0.0.1`. Ele SHALL devolver a URL do espaço único com o canvas encaixado ao lado do grafo (ou do espaço sem canvas, sem id) e MUST NOT abrir o navegador. Se a porta estiver ocupada por outro programa, SHALL falhar com uma mensagem que sugere outra porta.

#### Scenario: Servidor já no ar
- **WHEN** `kg servir --host 127.0.0.1` já está rodando na porta 8765 e `canvas_abrir` é chamado com o id `fluxo-de-saque`
- **THEN** a resposta é `http://127.0.0.1:8765/index.html#c=fluxo-de-saque` e nenhum servidor novo é iniciado

### Requirement: Instalação reversível por host
`kg instalar` SHALL registrar o servidor MCP nos alvos pedidos (padrão: os detectados entre `claude`, `codex`, `cursor` e `opencode`), usando o formato de configuração de cada host, e copiar a skill `kg` para os hosts com diretório de skills. Antes de alterar um arquivo existente, SHALL criar um backup ao lado dele. Rodar de novo MUST NOT duplicar entradas; uma entrada `kg` diferente, criada pelo usuário, MUST NOT ser sobrescrita sem `--forcar`. `--projeto <dir>` registra o Claude Code no `.mcp.json` do diretório em vez da configuração do usuário. `--simular` mostra o que seria feito sem escrever. `kg desinstalar` SHALL remover apenas as entradas e as skills que o kg instalou, com backup.

#### Scenario: Instalação idempotente
- **WHEN** `kg instalar --alvos codex` roda duas vezes
- **THEN** `~/.codex/config.toml` tem uma única seção `[mcp_servers.kg]` e há um backup da versão anterior à primeira alteração

#### Scenario: Entrada do usuário preservada
- **WHEN** `~/.cursor/mcp.json` já tem uma entrada `kg` apontando para outro comando
- **THEN** `kg instalar --alvos cursor` não a altera e avisa que é preciso `--forcar`

### Requirement: Diagnóstico
`kg doutor` SHALL informar, por alvo, se o host foi detectado, se o servidor MCP está registrado e aponta para este checkout, se a skill está instalada e atualizada, e se `kg mcp` responde a `initialize`. O código de saída MUST ser 1 quando algum alvo instalado estiver inconsistente.

#### Scenario: Skill desatualizada
- **WHEN** a skill instalada difere da versão em `skills/kg/`
- **THEN** o doutor marca a skill como desatualizada e sugere `kg instalar`

### Requirement: Skill distribuída
O repositório SHALL ter a skill `skills/kg/SKILL.md`, que orienta o agente a consultar o grafo antes de explorar, registrar o que aprender, e criar canvases para explicações (quando usar, como escolher blocos e padrões pela pergunta, como lidar com erros `codigo/caminho/dica`, revisão otimista e documentação profunda), e o guia `skills/kg/canvas.md` com o contrato da DSL e o catálogo de padrões.

#### Scenario: Skill instalada no Claude Code
- **WHEN** `kg instalar --alvos claude` roda
- **THEN** `~/.claude/skills/kg/SKILL.md` existe com o mesmo conteúdo de `skills/kg/SKILL.md`
