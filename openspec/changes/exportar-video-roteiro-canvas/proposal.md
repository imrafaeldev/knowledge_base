## Why

O roteiro coreografado de um diagrama só existe dentro do navegador: para mostrá-lo em uma apresentação, mensagem ou documentação é preciso abrir o canvas e tocar o player. Um botão que grave a animação em vídeo permite compartilhar a explicação como arquivo, sem depender do viewer.

## What Changes

- Adicionar ao player do roteiro um botão "Exportar vídeo" que reproduz o roteiro da cena atual do início ao fim, grava o diagrama animado e baixa um arquivo WebM.
- Gravação inteiramente no navegador: o SVG do diagrama (incluindo fades, câmera e comentários) é rasterizado quadro a quadro em um `<canvas>` e capturado por `MediaRecorder`.
- Vídeo de resolução fixa, com o diagrama centralizado sobre o fundo do tema, sem controles nem painel de explicação.
- Controle de gravação (parar/cancelar), anúncio de progresso e mensagem clara quando o navegador não suporta a captura.
- Sem dependências novas, sem servidor, sem alterar a DSL, o grafo persistido ou o validador Python.

## Capabilities

### New Capabilities

- `conhecimento-canvas/exportacao-video`: exportação da reprodução de um roteiro de diagrama como vídeo WebM a partir do leitor.

### Modified Capabilities

Nenhuma. Reutiliza o player de `conhecimento-canvas/narrativas` sem mudar seus requisitos.

## Impact

Novo módulo `knowledge/viewer/leitor/exportar-video.js`, carregado em `knowledge/viewer/canvas.html`; ponto de integração pequeno em `knowledge/viewer/leitor/roteiro.js` (botão e estilos em `canvas.css`); testes de navegador em `tests/viewer/` e testes das funções puras; documentação em `skills/kg/canvas.md`. Sem áudio, sem MP4 e sem exportação de roteiros que dependam de escolha de ramo além do caminho linear.
