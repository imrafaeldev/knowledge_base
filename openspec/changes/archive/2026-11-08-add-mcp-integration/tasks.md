## 1. Camada de serviço

- [x] 1.1 `scripts/kglib/servico.py` com as operações do grafo e dos canvases recebendo dicionários; `kg.py` passa a usá-la; verificar que os testes Python existentes passam sem mudança

## 2. Servidor MCP

- [x] 2.1 `scripts/kglib/mcp.py`: laço stdio, `initialize`, `ping`, `tools/list`, `tools/call`, erros `-32601`/`-32700`, resultados com `isError`; verificar com teste que conversa com `kg mcp` por subprocess
- [x] 2.2 Ferramentas do grafo e dos canvases com esquemas de entrada e autoria (`por` ou `KG_AGENTE`); verificar criação pelo MCP e leitura pela CLI, e conflito de revisão
- [x] 2.3 `canvas_abrir` com servidor só em 127.0.0.1, reuso de servidor existente e erro de porta ocupada; verificar com teste

## 3. Instalação

- [x] 3.1 `scripts/kglib/instalacao.py` e comandos `instalar`, `desinstalar`, `doutor` para claude, codex, cursor e opencode, com backup, idempotência, `--projeto`, `--simular` e `--forcar`; verificar com `HOME` temporário
- [x] 3.2 Skill `skills/kg/SKILL.md` e guia `skills/kg/canvas.md`; verificar cópia e detecção de skill desatualizada pelo doutor

## 4. Documentação

- [x] 4.1 Atualizar o README com canvases, leitor, deep e MCP; rodar todas as suítes e verificar que passam
