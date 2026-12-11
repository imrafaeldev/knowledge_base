## Why

Texto e cartões explicam pouco quando a pergunta é "o que compõe", "em que ordem", "por que acontece" ou "o que mudou". O OpenCanvas resolve isso com um catálogo de padrões visuais escolhidos pela natureza da informação, diagramas com layout automático (o agente nunca informa coordenadas), procedência explícita de cada relação e narrativas animadas passo a passo. Trazer isso ao kg dá aos agentes um vocabulário visual honesto para explicar o que está no grafo.

## What Changes

- Bloco `visual` com 12 padrões, cada um respondendo a uma pergunta: `anatomia`, `matriz`, `maquina-estados`, `vista-explodida`, `sequencia`, `causa-efeito`, `espectro`, `antes-depois`, `arvore-decisao`, `fluxo-dados`, `codigo-anotado` e `linha-tempo`. Cada padrão tem esquema fechado, ids locais, referências verificadas e regras estruturais (ciclos proibidos onde não fazem sentido, uma raiz na árvore de decisão, linhas dentro do trecho de código etc.).
- **Procedência** `verificado|inferido|hipotetico` em entidades e relações, exibida como texto, nunca só como cor; ausência não equivale a verificação.
- Bloco `diagrama` (nós, arestas, direção, `distribuicao: camadas|grupos`), com layout em camadas calculado pelo leitor, nós dimensionados pelo conteúdo, rótulos de aresta legíveis e passagem para o eixo vertical em telas estreitas. Nós podem apontar para nós do kg (`no`).
- Interações locais nos diagramas e grafos: selecionar um nó destaca as conexões e atenua o resto, zoom, tela cheia e lista de adjacências como alternativa textual.
- **Narrativas animadas**: `roteiro` no topo do documento, com cenas e passos sobre os nós e arestas de um `diagrama` (`revelar`, `focar`, `transferir`, `transformar`, `ramificar`, `explicar`). Linha do tempo com tocar, pausar, avançar, voltar, reiniciar, velocidade e escolha de ramos; qualquer passo é reconstruído do zero; movimento reduzido mostra o estado final de cada passo.
- O bloco `grafo` (recorte vivo do kg) passa a usar o mesmo motor de layout e as mesmas interações.

## Capabilities

### New Capabilities
- `conhecimento-canvas/padroes-visuais`: bloco `visual` com os 12 padrões, bloco `diagrama`, procedência, layout automático e interações.
- `conhecimento-canvas/narrativas`: `roteiro` com cenas, passos e operações, e a reprodução no leitor.

### Modified Capabilities
<!-- nenhuma: os blocos do núcleo e o leitor não mudam de comportamento -->

## Impact

- `scripts/kglib/canvas_visuais.py` (esquemas e regras dos padrões, diagrama e roteiro), registrado no validador do núcleo.
- `knowledge/viewer/canvas/layout.js` (puro, testável no Node), `visuais.js`, `diagrama.js`, `roteiro.js`, e estilos em `canvas.css`.
- Fixtures `tests/fixtures/canvas/visuais.json` e `roteiro.json`; testes Python, Node e de navegador.
