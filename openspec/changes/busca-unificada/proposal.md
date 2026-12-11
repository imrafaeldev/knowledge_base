## Why

A busca do kg só tem uma regra: o termo precisa aparecer como substring, e todos os termos precisam aparecer. Com os dados reais do enginex (205 nós, 45 canvases) isso falha em casos simples: `wallets` não acha `wallet`, `notificacao email` devolve zero resultados porque faltou um dos termos, `carteira` não acha `servico:enginex-wallet`, e em `wallet` o serviço central aparece em 4º, atrás de nós de benchmark. A busca também está espalhada: `kg_buscar` só procura em nós, `canvas_buscar` só em canvases, e a paleta (Ctrl+K) olha só o título, a descrição e as tags dos canvases. Assim, nem o agente nem a pessoa conseguem chegar rápido ao trecho certo.

## What Changes

- **Motor de busca único**, compartilhado pela CLI, pelo MCP e pelo visualizador, e com a paridade Python × JS verificada pela fixture:
  - ranking BM25 por campo, com os pesos atuais (título > tags > id > resumo > detalhes > arestas);
  - radicalização leve de plurais PT/EN (`wallets`→`wallet`, `notificações`→`notificacao`);
  - prefixo (o termo ainda sendo digitado) e tolerância a erro de digitação (distância de edição 1–2, conforme o tamanho do termo);
  - bônus para título ou apelido exato e para nós centrais (grau);
  - **resultados parciais** quando nenhum documento tem todos os termos, com os termos ausentes indicados ("faltando: email");
  - **trechos** com os termos destacados.
- **Corpus unificado**: nós, canvases e seções de canvas. Um canvas encontrado traz as seções que casaram (como os sitelinks do Google), cada uma com link direto (`#c=<id>&secao=<id>`).
- **Apelidos nos nós**: campo opcional `apelidos` (sinônimos, siglas, nome em outro idioma), com o mesmo peso do título. Mudar só os apelidos não revalida o nó, assim como mudar o domínio.
- **Sinônimos do projeto**: `schema.json` ganha `sinonimos` (grupos de termos equivalentes, como `["carteira", "wallet"]`), que expandem a consulta.
- **BREAKING** `kg_buscar` / `kg buscar --json` passam a devolver um objeto `{resultados, termosAusentes, parcial, total}` em vez de uma lista, com nós e canvases misturados num ranking só. Cada resultado traz `natureza` (`no` | `canvas`), `trecho`, `link` e, nos canvases, `secoes`. O filtro `natureza: "no"` restringe a nós. Os campos atuais de cada nó continuam iguais, e `canvas_buscar` continua existindo, agora sobre o mesmo motor e com a mesma saída em lista de antes.
- **Página de resultados** no visualizador (`busca.html?q=`), no estilo do Google:
  - cartão de destaque para a entidade principal, com vizinhos e canvases;
  - lista com trechos destacados e facetas por natureza, tipo, domínio, status e tarefa;
  - estado na URL, temas compartilhados e layout que funciona no celular.
- **Paleta Ctrl+K**: busca no conteúdo e nas seções dos canvases e ganha o item "Ver todos os resultados".
- **Rota** somente leitura `canvas/textos.json` (servidor e build estático), com o texto das seções de cada canvas, para o visualizador buscar no conteúdo.

## Capabilities

### New Capabilities

- `grafo-conhecimento/busca`: motor de busca unificado: corpus, radicalização, prefixo e tolerância a erro, sinônimos e apelidos, ranking, parciais, trechos, filtros, contrato de saída para agentes e paridade.
- `grafo-conhecimento/pagina-de-busca`: página de resultados do visualizador, com cartão de destaque, trechos, facetas e links profundos.

### Modified Capabilities

- `grafo-conhecimento/modelo`: a Estrutura de nó ganha `apelidos`; a Busca textual passa a remeter ao motor unificado.
- `grafo-conhecimento/visualizador`: a Busca segue o motor unificado; as rotas somente leitura ganham `canvas/textos.json`.
- `conhecimento-canvas/espaco-de-trabalho`: a Busca unificada da paleta cobre o conteúdo e as seções dos canvases e leva à página de resultados.

## Impact

- **Python**: `scripts/kglib/busca.py` (motor novo), `canvas.py` (`buscar` sobre o motor, extração de seções), `modelo.py` (`apelidos`), `servico.py`, `mcp.py` (parâmetros `natureza`, `apelidos`, `remover_apelidos`), `servidor.py` (rota `canvas/textos.json`), `scripts/kg.py` (`--natureza`, `--apelido`, saída humana com trechos e parciais).
- **Visualizador**: `knowledge/viewer/busca.js` (espelho do motor), `palette.js`, `painel.js` (apelidos no inspector), página nova `busca.html` + `pagina-busca.js`/`.css`; `viewer/build.sh` gera `canvas/textos.json`.
- **Dados**: `knowledge/schema.json` e `data/*/schema.json` ganham `sinonimos` (opcional). Nenhuma migração: nós sem `apelidos` continuam válidos.
- **Testes**: a fixture `tests/fixtures/kg_busca.json` é reescrita com canvases, apelidos, sinônimos e consultas novas (as ordens esperadas mudam); entram testes Python e de navegador novos para a página.
- **Agentes**: `skills/kg/SKILL.md` passa a pedir apelidos ao registrar nós e explica o resultado misto do `kg_buscar`.
- Sem dependências novas; continua offline e somente leitura no visualizador.
