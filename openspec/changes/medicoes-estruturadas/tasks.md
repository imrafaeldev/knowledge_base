## 1. Catálogo e registro

- [x] 1.1 Validar `metricas` no schema e `medicoes` nos nós em `validar_grafo`; testes em `tests/test_kg_medicoes.py`
- [x] 1.2 Implementar `medicoes.registrar` (validação, segredos, idempotência, sem revalidação) com testes dos cenários
- [x] 1.3 Expor `kg_medir`, `kg_metricas` (listar/adicionar no schema dos dados) e os comandos `kg medir` / `kg metricas`; testes de MCP

## 2. Consulta

- [x] 2.1 Implementar `medicoes.consultar` (filtros, séries ordenadas, último valor, variação, melhor valor, obsoletos fora) com testes
- [x] 2.2 Expor `kg_medicoes` e `kg medicoes --json`; teste de MCP

## 3. Canvas

- [x] 3.1 Aceitar `medicoes` em `visual` `barras`/`linhas`/`area` em `canvas_visuais.py` (exclusivo com `dados`, métrica e alvos existentes); testes em `tests/test_kg_canvas_graficos.py`
- [x] 3.2 Resolver a consulta no leitor (mesma semântica do Python), com estado vazio e fonte por ponto; fixture de paridade em `tests/fixtures/` e teste em `tests/viewer/test_graficos.mjs`
- [x] 3.3 Verificar no navegador um canvas de fixture com gráfico de medições nos dois temas e em largura de celular

## 4. Documentação

- [x] 4.1 Documentar medições e o gráfico vivo no README, em `skills/kg/SKILL.md` e em `skills/kg/canvas.md`; rodar as suítes Python e do visualizador
