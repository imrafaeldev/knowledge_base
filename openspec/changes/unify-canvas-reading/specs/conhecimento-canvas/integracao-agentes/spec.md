## MODIFIED Requirements

### Requirement: Abrir um canvas sem abrir o navegador
`canvas_abrir` SHALL verificar se há um visualizador do kg respondendo em `127.0.0.1` na porta pedida (padrão 8765) e, se não houver, iniciá-lo em segundo plano escutando só em `127.0.0.1`. Ele SHALL devolver a URL do espaço único com o canvas encaixado ao lado do grafo (ou do espaço sem canvas, sem id) e MUST NOT abrir o navegador. Ele SHALL aceitar `secao` e `foco` (booleano) para montar a URL; o legado `perfil` SHALL ser aceito e convertido (`guiado` vira `foco`). Se a porta estiver ocupada por outro programa, SHALL falhar com uma mensagem que sugere outra porta.

#### Scenario: Servidor já no ar
- **WHEN** `kg servir --host 127.0.0.1` já está rodando na porta 8765 e `canvas_abrir` é chamado com o id `fluxo-de-saque`
- **THEN** a resposta é `http://127.0.0.1:8765/index.html#c=fluxo-de-saque` e nenhum servidor novo é iniciado

#### Scenario: Abrir no Foco
- **WHEN** `canvas_abrir` é chamado com id `fluxo-de-saque`, `secao: "validacao"` e `foco: true`
- **THEN** a resposta é `http://127.0.0.1:8765/index.html#c=fluxo-de-saque&secao=validacao&foco=1`
