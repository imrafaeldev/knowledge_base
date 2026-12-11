## 1. Arestas

- [x] 1.1 Token `--aresta` e estilo neutro em repouso (largura 0,6–2,2 px, opacidade 0,5, seta menor)
- [x] 1.2 Cor da categoria, `larguraDest` e tracejado de status em hover, foco, seleção, caminho e impacto
- [x] 1.3 Arestas atenuadas pelo foco com opacidade 0,06
- [x] 1.4 Legenda explica que a cor aparece sob demanda

## 2. Regiões e grupos

- [x] 2.1 Regiões de domínio como união de círculos, rótulo com halo sobre o nó de maior grau
- [x] 2.2 Camada `regioes` fora do padrão (`camadas=regioes,grade` liga); oculta com agrupamento
- [x] 2.3 `forcasLocais` e `empacotar` puros em `grupos.js`, com testes em `test_puras.mjs`
- [x] 2.4 Layout agrupado (forças) em blocos empacotados; reempacota ao expandir grupo grande
- [x] 2.5 Molduras discretas, título completo, relações entre grupos em segundo plano

## 3. Barra lateral

- [x] 3.1 Seção "Visão" enxuta e "Ajustes de layout" recolhido
- [x] 3.2 Cabeçalho "Filtros" com "Limpar filtros" condicional
- [x] 3.3 Facetas secundárias e legenda recolhidas por padrão; resumo `.ativo`
- [x] 3.4 "todos/nenhum" como links; tipos e relações sem uso ocultos
- [x] 3.5 Testes de navegador ajustados (seções recolhidas, camadas padrão, cor sob demanda)
