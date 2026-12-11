## Why

O roteiro atual revela e destaca elementos, mas não permite dirigir a câmera, ocultar elementos após sua aparição nem associar comentários temporários ao diagrama. Essas limitações dificultam explicar visualmente processos complexos sem dividir a narrativa em vários diagramas.

## What Changes

- Ampliar a DSL de roteiros de diagramas com ocultação e revelação com transições, enquadramento semântico de elementos e retorno à visão completa.
- Permitir comentários temporários associados a nós ou arestas, com entrada e saída suaves.
- Definir duração, execução simultânea, reconstrução determinística dos passos e interação com ramificações, controles, movimento reduzido e apresentação estática.
- Preservar a compatibilidade dos roteiros existentes, validar referências e documentar exemplos utilizáveis.

## Capabilities

### New Capabilities

Nenhuma.

### Modified Capabilities

- `conhecimento-canvas/narrativas`: ampliar o vocabulário e a reprodução de roteiros coreografados sobre diagramas.

## Impact

Validação Python em `scripts/kglib/canvas_visuais.py`, estado e player em `knowledge/viewer/leitor/roteiro-estado.js` e `roteiro.js`, renderização de diagramas e estilos do viewer, documentação da DSL e testes Python e JavaScript. Não altera o grafo persistido nem introduz dependências ou código executável na DSL.
