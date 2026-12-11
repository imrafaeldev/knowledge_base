## 1. Autoria e sessão

- [x] 1.1 Gerar/ler a sessão no servidor MCP e na CLI e propagar `por`/`sessao` até `servico`; recusar escrita sem autor com `AUTORIA_AUSENTE`; atualizar `tests/kg_apoio.py` e testar a recusa
- [x] 1.2 Gravar `origem` em `adicionar_no`, `atualizar_no`, `ligar`, `revalidar_item` e `por`/`sessao` em `ciclo._registrar`; testes dos cenários de criação e atualização
- [x] 1.3 Registrar `sessao` no histórico de canvases e remover o fallback `"desconhecido"` para escritas novas; teste em `tests/test_kg_canvas.py`

## 2. Fontes não commitadas

- [x] 2.1 Detectar arquivo não commitado/não rastreado em `fontes.normalizar` e gravar `naoCommitado` com aviso; teste com repositório git temporário
- [x] 2.2 Remover a marcação e atualizar `commit` em `verificar_fontes` quando o arquivo for commitado sem mudança; teste

## 3. Consultas e saúde

- [x] 3.1 Filtro `por` em `buscar` e `pendentes`, `porAgente`/`semAutoria` em `saude`; testes
- [x] 3.2 Implementar `kg sessao <id>` e `kg_sessao` (nós, arestas, canvases); teste de MCP

## 4. Migração e documentação

- [x] 4.1 Completar `origem` com `desconhecido` na manutenção, aceitar em `validar_grafo`, rodar sobre `data/enginex` e conferir com `kg validar`
- [x] 4.2 Atualizar README e `skills/kg/SKILL.md` (autoria obrigatória, aviso de código não commitado) e rodar a suíte Python
