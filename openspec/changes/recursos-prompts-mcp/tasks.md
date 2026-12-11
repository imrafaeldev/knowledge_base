## 1. Resources

- [x] 1.1 Criar `scripts/kglib/mcp_recursos.py` (parse de URI, leitura de nó/aresta em Markdown, canvas e seção em JSON, saúde, listagem paginada, templates) com testes em `tests/test_kg_mcp.py`
- [x] 1.2 Anunciar `resources` e responder `resources/list`, `resources/templates/list` e `resources/read` em `mcp.responder`; testes dos três cenários

## 2. Assinaturas

- [x] 2.1 Trava de escrita no stdout e thread de observação por `mtime`/etag ligada sob demanda; `resources/subscribe`/`unsubscribe` com limite; teste que grava o canvas por outro processo e espera a notificação
- [x] 2.2 `notifications/resources/list_changed` ao criar ou remover canvas/nó; teste

## 3. Prompts

- [x] 3.1 Escrever `skills/kg/prompts/kg-comecar.md`, `kg-registrar.md`, `kg-explicar.md` e `kg-revisar-canvas.md` a partir das seções da skill
- [x] 3.2 Criar `scripts/kglib/mcp_prompts.py` (`prompts/list`, `prompts/get`, argumentos obrigatórios, resources incorporados) com testes por prompt

## 4. Verificação e documentação

- [ ] 4.1 Conferir num host real (Claude Code) que os resources aparecem para anexar e os prompts como comandos
- [x] 4.2 Documentar URIs, assinaturas e prompts no README e apontar a skill para os prompts; rodar a suíte Python
