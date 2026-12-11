## 1. Base móvel

- [x] 1.1 Corrigir as abas do painel ocultas sem canvas e adicionar `viewport-fit=cover`; verificar que as abas não são visíveis em desktop sem canvas
- [x] 1.2 `movel.js` e markup (barra inferior, véu, faixa de prévia): faixas xsmall/small, folhas fechadas por padrão, uma por vez, Escape/véu/"Grafo", foco devolvido; verificar no navegador

## 2. Layout e toque

- [x] 2.1 Cabeçalho compacto e CSS das folhas (larguras, canvas em tela cheia, área segura); verificar sem rolagem horizontal em 320/360/480/600/767 px
- [x] 2.2 Faixa de prévia ao selecionar, controles de zoom acima da barra, minimapa e status ocultos, toolbar só com ícones; verificar no navegador
- [x] 2.3 Alvos de 44 px nos controles principais e 24 px mínimos, campos a 16 px, também no leitor avulso e embutido; verificar por medição

## 3. Canvas no celular

- [x] 3.1 Canvas em folha de tela cheia, botão de voltar ao grafo, tocar num nó fecha a folha e a faixa oferece "Canvas"; verificar no navegador
- [x] 3.2 Modo compacto do leitor: cabeçalho enxuto com detalhes recolhidos, chips de seção, guiado com navegação na base, métricas em 2 colunas; verificar no navegador em 360 px e que o desktop não muda

## 4. Verificação

- [x] 4.1 `tests/viewer/test_movel.mjs` (faixas, folhas, barra, prévia, alvos, paisagem, 768 inalterado, axe); rodar todas as suítes e verificar que passam
