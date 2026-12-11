## MODIFIED Requirements

### Requirement: Canvases do nó no inspector
Ao selecionar um nó que é citado por algum canvas, o topo do inspector do grafo SHALL mostrar os canvases que o explicam (título e estado), e escolher um SHALL abri-lo encaixado ao lado do grafo. Para nós sem canvas, o inspector MUST permanecer como antes. A paleta de comandos SHALL ter a ação "Abrir canvases", que leva à seção Canvases da barra lateral.

#### Scenario: Nó sem canvas
- **WHEN** o projeto não tem canvases
- **THEN** o inspector e o resto do visualizador ficam idênticos ao comportamento anterior
