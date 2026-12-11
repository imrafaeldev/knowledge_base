## Context

Ver proposal.md. O player (`knowledge/viewer/leitor/roteiro.js`) é uma closure que expõe `KGC.roteiroAtivo` (`ir`, `tocar`, `pausar`, `sair`, `est`) e anima com Web Animations (fades), `requestAnimationFrame` (câmera por `viewBox`) e elementos SVG (comentários dentro do `<svg class="dg-svg">`). A reprodução automática termina quando `avancar` não tem próximo passo e chama `pausar`, o que já inclui o tempo de leitura do último passo. Os estilos do diagrama estão em `canvas.css` e dependem de variáveis CSS (`var(--sup-2)` etc.), que não existem num SVG isolado. O viewer é estático e offline, sem bundler nem dependências de runtime.

## Goals / Non-Goals

**Goals:** WebM direto do navegador, fiel ao que se vê na tela, sem dependências novas e sem tocar na DSL.

**Non-Goals:** MP4, áudio/narração, vídeo determinístico quadro a quadro independente do relógio, gravação de ramos, exportação do grafo vivo, exportação fora do navegador (servidor/Playwright).

## Decisions

1. **Gravar a reprodução real e capturar o que está na tela.** O gravador dirige o player existente (`ir(cena, 0)` + `tocar()`) e amostra o SVG a cada quadro. Alternativa: relógio injetável e renderização determinística do estado em cada instante. Rejeitada nesta mudança por exigir reescrever o player (Web Animations + rAF da câmera); a amostragem reaproveita 100% da lógica atual e garante que o vídeo mostre exatamente o que o usuário veria. Custo: a qualidade depende do desempenho do navegador durante a gravação.
2. **Rasterização do SVG por `Image` + data URL.** Cada amostra clona o `<svg>`, injeta um `<style>` autocontido e o desenha no canvas. Sem `foreignObject`, o canvas não fica contaminado (tainted) e `captureStream` funciona. Alternativa `html2canvas`/bibliotecas: dependência nova, descartada.
3. **Estilo autocontido.** O `<style>` é montado uma vez por gravação a partir das regras de `document.styleSheets` cujo seletor começa em `.dg-`/`.rt-` (ou casa elementos do SVG), com `var(--x)` resolvidos pelos valores computados do elemento `.diagrama`. Fontes: usa-se a pilha computada de `--fonte-ui`, caindo em fonte do sistema; fontes web não incorporadas são uma limitação aceita.
4. **Estado animado “assado” em cada quadro.** Web Animations e transições não sobrevivem à serialização; para cada elemento do SVG original e seu par no clone, copiam-se `opacity`, `visibility` e `display` computados para `style` inline. O `viewBox` atual (câmera) vem junto no clone.
5. **Resolução fixa, `captureStream(0)` + `requestFrame()`.** Canvas de 1280×720 (constante), fundo = cor computada da superfície do tema; o SVG é desenhado centrado com escala `min(W/w, H/h)` (sem distorção). Cada quadro pronto chama `track.requestFrame()`, e um laço assíncrono não acumula fila: se uma rasterização demora, o quadro intermediário é descartado e o timestamp real é preservado pelo `MediaRecorder`. Alternativa `captureStream(30)`: amostra duplicado sem controle quando a rasterização é lenta.
6. **Codec por detecção.** `MediaRecorder.isTypeSupported` em ordem `video/webm;codecs=vp9`, `vp8`, `video/webm`; bitrate fixo (~4 Mbps). Sem nenhum suportado ou sem `HTMLCanvasElement.captureStream`, o botão é criado desabilitado com texto explicativo.
7. **Integração mínima no player.** `exportar-video.js` expõe `KGC.criarBotaoVideo(ctx)` (e funções puras: seleção de mime, nome de arquivo, CSS embutido) e `roteiro.js` só o chama ao montar a barra de controles. Ao iniciar guarda `{cena, passo, ativo}`; ao terminar, cancelar ou falhar restaura (via `ir`/`sair`) e `pausar`, e libera trilhas, URLs de blob e timers. O fim é detectado quando `est.tocando` volta a `false` após o último passo (com `pausar` disparado pelo fim ou pelo usuário); `sair` cancela sem download.
8. **Caminho linear.** O fim natural do player em passo com `ramificar` também termina a gravação; o texto da região viva avisa que ramos não entram.

## Risks / Trade-offs

- [Rasterização lenta derruba o FPS] → diagramas são pequenos; laço sem fila e medição no teste; documentar que a gravação reflete o desempenho do navegador.
- [CSS ou fontes divergem do que está na tela] → estilos resolvidos por valores computados e teste de pixel em um quadro conhecido.
- [Aba em segundo plano reduz `rAF` e congela a gravação] → anunciar na UI que a aba deve ficar visível durante a gravação.
- [Navegadores sem WebM/`captureStream` (ex.: Safari antigo)] → detecção com botão desabilitado e explicação.
- [Duração do vídeo = duração real da reprodução] → respeita velocidade escolhida; é possível interromper a qualquer momento.

## Migration Plan

Aditivo: sem dados nem DSL novos. Rollback = remover o módulo, a tag `<script>` e a chamada no player.
