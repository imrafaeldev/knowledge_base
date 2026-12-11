## Context

Hoje o layout é uma grade `--lf | 1fr | --lp` com gavetas sobrepostas abaixo de 1024 px (`@media`) e o estado de abertura vem de `prefLer("paineis")`. O canvas é um iframe no painel direito (`espaco.js`). Nada trata toque: controles de 28–32 px, toolbar larga, minimapa e status ocupando espaço.

## Goals / Non-Goals

**Goals:** usar bem celulares de 320 a 767 px; reaproveitar o máximo do desktop; zero mudança a partir de 768 px.

**Non-Goals:** app nativo/PWA instalável; gestos de deslizar para abrir folhas; layout específico para 768–1023 px.

## Decisions

1. **Folhas por atributo no `body`** (`data-folha="filtros|painel|canvas"`), não pelas classes `recolhido`/`--lp` do desktop. No móvel, o CSS ignora essas preferências; a lógica fica em `movel.js` (`KG.movel`), que só liga quando `matchMedia("(max-width: 767px)")` é verdadeiro e reage a mudanças de largura/orientação.
2. **Folhas ocultas com `visibility: hidden`** (com transição de `transform`), para sair da ordem de tabulação e da árvore de acessibilidade; `inert` não é usado por compatibilidade.
3. **Barra inferior e faixa de prévia** como elementos novos em `index.html`, escondidos por CSS fora do móvel. A barra substitui os botões de painéis do cabeçalho.
4. **Canvas em folha**: reaproveita o `#painel` com a aba Canvas; no móvel `espaco.js` pede a folha `canvas` (tela cheia) e ignora a largura de leitura. A mensagem `kg:focar` fecha a folha e a faixa de prévia ganha o botão "Canvas".
5. **Alvos de toque por CSS** no mesmo `@media (max-width: 767px)`, mais `@media (pointer: coarse)` só para tablets de toque nas barras principais não é necessário (Non-Goal). Campos a 16 px evitam o zoom automático do iOS.
6. **Viewport**: `<meta viewport>` com `viewport-fit=cover` e `env(safe-area-inset-*)` na barra inferior.
7. **Correção das abas**: `.abas-painel[hidden] { display: none }`.

## Risks / Trade-offs

- [Cytoscape com `isMobile` e pinça] → já trata toque; o teste confirma seleção por toque e zoom por botões, e a pinça é verificada pela API de eventos do Playwright sem gesto real.
- [Preferências de painel do desktop salvas no mesmo navegador] → o móvel as ignora, e elas continuam valendo ao voltar para ≥ 768 px.
- [Dois layouts para manter] → um único conjunto de componentes; só o contêiner muda.
