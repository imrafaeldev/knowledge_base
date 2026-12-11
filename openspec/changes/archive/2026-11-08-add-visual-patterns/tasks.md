## 1. Validação

- [x] 1.1 `scripts/kglib/canvas_visuais.py` com envelope `visual` e os 12 padrões (esquemas, limites, referências, ciclos, árvore, linhas); verificar com um caso válido e um inválido por padrão
- [x] 1.2 Bloco `diagrama` (referências internas, `no` existente no grafo) e campo de topo `roteiro` (alvos, ramos, ids únicos); verificar com testes Python

## 2. Motor de layout

- [x] 2.1 `knowledge/viewer/leitor/layout.js` puro (camadas, ciclos, baricentro, coordenadas, grupos, LR/TB); verificar no Node determinismo, ausência de sobreposição e ciclos

## 3. Renderização

- [x] 3.1 `leitor/diagrama.js`: SVG com nós medidos, rótulos de aresta com fundo, seleção que destaca conexões, zoom, ajuste, tela cheia, lista de adjacências e eixo vertical abaixo de 640 px; usar também no bloco `grafo`; verificar no navegador
- [x] 3.2 `leitor/visuais.js`: os 12 padrões, com procedência como texto e traço e alternativa textual; verificar cada padrão no navegador em 1440 e 320 px
- [x] 3.3 `leitor/roteiro-estado.js` e `leitor/roteiro.js`: estado por passo (função pura), controles, velocidade, ramos, movimento reduzido e versão estática; verificar no Node a reconstrução e no navegador os controles

## 4. Verificação

- [x] 4.1 Fixture `tests/fixtures/canvas/visuais.json` (12 padrões, diagramas e roteiro); testes de navegador com axe nos dois temas, sem rolagem horizontal em 320 px e sem rede externa; verificar que passam com o restante da suíte
