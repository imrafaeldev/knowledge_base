## 1. Núcleo puro e testável

- [x] 1.1 Criar `knowledge/viewer/leitor/exportar-video.js` com funções puras exportadas em `KGC` e `module.exports`: `escolherMime(MediaRecorder)`, `nomeArquivo(titulo, cena)` (seguro, `.webm`), `ajustarEm(w, h, W, H)` (escala e offset sem distorção) e `montarCss(regras, resolver)` (filtra seletores `.dg-`/`.rt-` e resolve `var(--x)`)
- [x] 1.2 Cobrir as funções puras em `tests/viewer/test_canvas_puras.mjs`

## 2. Rasterização e gravação

- [x] 2.1 Implementar `quadroSvg(svg, css)`: clona o SVG, copia `opacity`/`visibility`/`display` computados do original para o clone, injeta o `<style>` e devolve a `Image` decodificada (sem `foreignObject`)
- [x] 2.2 Implementar o gravador: canvas 1280×720 com fundo do tema, `captureStream(0)` + `requestFrame()`, laço sem fila, `MediaRecorder` com bitrate fixo, coleta de `dataavailable` e `Blob` final
- [x] 2.3 Controlar o ciclo: salvar estado do player, `ir(cena, 0, true)` + `tocar()`, detectar o fim (`est.tocando` falso), restaurar o estado e liberar trilhas, URLs e timers em término, parada, cancelamento (`sair`/desmontagem) e falha; impedir gravações simultâneas
- [x] 2.4 Disparar o download via `<a download>` com o nome seguro; não baixar quando cancelado ou vazio

## 3. Integração e acessibilidade

- [x] 3.1 `KGC.criarBotaoVideo(ctx)` retorna o botão "Exportar vídeo" (alterna para "Parar gravação"), desabilitado com texto explicativo quando faltar `MediaRecorder`/`captureStream`/WebM
- [x] 3.2 Adicionar o botão aos controles em `roteiro.js` e a tag `<script>` em `canvas.html` antes de `roteiro.js`; estilos mínimos em `canvas.css` (alvo de toque, estado gravando)
- [x] 3.3 Anunciar início, término, parada, falha e a nota de ramos não incluídos pela região viva; avisar para manter a aba visível

## 4. Testes de navegador e documentação

- [x] 4.1 Criar `tests/viewer/test_canvas_video.mjs` (Playwright) usando `tests/fixtures/canvas/coreografia.json`: gravar a cena inteira, verificar blob WebM não vazio com `video/webm`, download com nome seguro e restauração do player
- [x] 4.2 Testar parada antecipada (vídeo parcial), cancelamento por `sair` (sem download), falha simulada (sem download, player utilizável), movimento reduzido e navegador sem suporte (botão desabilitado)
- [x] 4.3 Verificar um quadro do vídeo (decodificado em `<video>` → canvas) contra o fundo do tema e a presença do diagrama; adicionar o arquivo ao script `test` de `tests/viewer/package.json`
- [x] 4.4 Documentar o botão, limites (WebM, caminho linear, aba visível, sem áudio) e o teste em `skills/kg/canvas.md`
