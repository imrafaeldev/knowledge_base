## 1. DSL e armazenamento

- [x] 1.1 Validar o campo `trilha` em `canvas_dsl.py` (público, domínio, passos, alvo único, referências existentes, sem trilha como passo) com testes de erro por caminho em `tests/test_kg_canvas.py`
- [x] 1.2 Marcar trilhas no índice e no resumo (tipo, passos, tempo total) e em `canvas_listar`, inclusive "canvases que referenciam este" para os alvos; testes
- [x] 1.3 Desatualização por passo em `canvas.verificar` (removido, seção sumida, nó obsoleto) e indicação de passo com canvas desatualizado; testes

## 2. Visualizador

- [x] 2.1 Criar `knowledge/viewer/trilhas.js` com a lista (barra lateral e página de projetos) e o condutor (passo, porque, anterior/próximo, progresso, sinal de desatualizada); teste em `tests/viewer/test_trilhas.mjs`
- [x] 2.2 Abrir cada passo no espaço de trabalho, `#t=&passo=` na URL e progresso local com "continuar de onde parou"; testes de navegação e de recarregamento
- [x] 2.3 Conferir no navegador uma trilha de fixture em desktop e celular, nos dois temas, e rodar `test_a11y.mjs`

## 3. Documentação

- [x] 3.1 Documentar o campo `trilha` em `skills/kg/canvas.md` e a orientação "uma trilha por domínio" em `skills/kg/SKILL.md` e no README; rodar as suítes
