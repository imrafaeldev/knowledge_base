## ADDED Requirements

### Requirement: Trecho e estado das fontes
O servidor local SHALL servir, por uma rota só leitura, o trecho de uma fonte identificada pelo item (nó, aresta ou canvas) e pelo índice da fonte nele. A rota MUST servir apenas fontes que estão registradas nesse item, MUST recusar caminhos que saiam do repositório da fonte, MUST limitar o trecho a 200 linhas (as linhas registradas mais até 5 de contexto de cada lado) e MUST mascarar o que o detector de segredos do kg identifica. A resposta SHALL incluir o estado atual da fonte (`confere`, `movida` com as novas linhas, `alterada`, `removida`, `indisponivel` ou `nao-local`), o link para abrir no editor configurado em `KG_EDITOR` (`vscode`, `cursor`, `idea` ou `nenhum`) e, quando o repositório tem remoto GitHub ou GitLab, o link permanente para o arquivo no commit gravado e nas linhas registradas.

#### Scenario: Trecho de código citado
- **WHEN** o visualizador pede a fonte 0 de `servico:enginex-wallet`, que cita `internal/withdraw/service.go` linhas 42–60
- **THEN** recebe as linhas 37–65, o estado `confere`, o link `vscode://file/...service.go:42` e o link do remoto no commit gravado

#### Scenario: Caminho não registrado
- **WHEN** alguém pede à rota um índice de fonte que o item não tem, ou tenta um caminho fora do repositório
- **THEN** o servidor responde com erro e não lê nenhum arquivo

#### Scenario: Segredo no trecho
- **WHEN** o trecho citado contém uma linha que o detector classifica como segredo
- **THEN** o valor aparece mascarado na resposta

### Requirement: Fontes no painel de detalhes
O painel de detalhes SHALL permitir expandir cada fonte para ver o trecho com numeração de linhas, mostrar o estado atual com rótulo e ícone (não só cor) e oferecer os links de editor e remoto quando existirem. Fontes `pesquisa` e `conversa` MUST mostrar a referência, e as URLs MUST abrir em nova aba. O carregamento do trecho MUST ocorrer só quando a fonte é expandida.

#### Scenario: Conferir um fato antes de confiar
- **WHEN** a pessoa seleciona um nó e expande a fonte
- **THEN** vê o trecho citado, o estado `alterada` destacado por rótulo e o link para abrir no editor

#### Scenario: Repositório ausente
- **WHEN** o repositório da fonte não está clonado nesta máquina
- **THEN** o painel mostra `indisponível` e, se houver remoto conhecido no registro, só o link remoto
