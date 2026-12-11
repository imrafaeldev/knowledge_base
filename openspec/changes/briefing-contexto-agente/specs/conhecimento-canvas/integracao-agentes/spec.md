## MODIFIED Requirements

### Requirement: Ferramentas do grafo e dos canvases
O servidor SHALL oferecer `kg_buscar`, `kg_contexto`, `kg_mostrar`, `kg_vizinhos`, `kg_pendentes`, `kg_saude`, `kg_adicionar_no`, `kg_atualizar_no`, `kg_ligar`, `kg_revalidar`, `canvas_criar`, `canvas_obter`, `canvas_atualizar`, `canvas_listar`, `canvas_buscar`, `canvas_remover`, `canvas_validar`, `canvas_deep` e `canvas_abrir`. Cada ferramenta MUST aplicar as mesmas validações, a mesma trava e a mesma escrita atômica da CLI, e devolver no conteúdo de texto o mesmo JSON que o comando equivalente com `--json`. Um erro de validação SHALL voltar como resultado com `isError: true` e um JSON com `codigo`, `mensagem`, `caminho` e `dica`, sem derrubar o servidor.

#### Scenario: Canvas criado pelo MCP e lido pela CLI
- **WHEN** um agente cria um canvas com `canvas_criar` e outro roda `kg canvas mostrar <id> --json`
- **THEN** o documento e a revisão são os mesmos

#### Scenario: Conflito de revisão pelo MCP
- **WHEN** `canvas_atualizar` é chamado com uma revisão desatualizada
- **THEN** o resultado tem `isError: true` e o código `CANVAS_REVISAO_CONFLITANTE`
