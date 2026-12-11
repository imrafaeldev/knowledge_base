## 1. Servidor

- [x] 1.1 Criar `scripts/kglib/fonte_previa.py` (resolução por item+índice, contenção no repositório, recorte com contexto, máscara de segredos, estado, links de editor e remoto) com testes em `tests/test_kg_fonte_previa.py`
- [x] 1.2 Rota `GET /fonte.json` (raiz e por projeto), restrita a 127.0.0.1 salvo `KG_FONTES_REMOTAS=1`; testes em `tests/test_kg_servidor.py` para índice inválido, caminho fora do repo e host não local

## 2. Visualizador e leitor

- [x] 2.1 Componente de fonte compartilhado (expansão sob demanda, trecho numerado, estado com rótulo e ícone, links) e uso em `painel.js`; teste em `tests/viewer/test_viewer.mjs`
- [x] 2.2 Usar o componente nas fontes do leitor e manter texto simples no canvas avulso exportado; teste em `tests/viewer/test_canvas.mjs`
- [x] 2.3 Conferir no navegador, com dados reais, uma fonte `confere`, uma `alterada` e uma `indisponível`, em desktop e celular

## 3. Documentação

- [x] 3.1 Documentar `KG_EDITOR`, a rota e a restrição de host no README; rodar as suítes
