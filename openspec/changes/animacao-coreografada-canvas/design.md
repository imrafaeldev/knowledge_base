## Context

O validador em `scripts/kglib/canvas_visuais.py` restringe operações e referências a blocos `diagrama`. `roteiro-estado.js` reconstrói o estado pelo predecessor calculado de cada passo; `roteiro.js` aplica classes e anima transferências. A revelação existente esconde inicialmente elementos em diagramas que tenham `revelar`; arestas entre nós visíveis podem aparecer implicitamente. O bloco `grafo` vivo é distinto e não é alvo de roteiros.

## Goals / Non-Goals

**Goals:** Estender a coreografia sem invalidar roteiros existentes, manter comportamento offline e permitir reconstrução previsível e leitura acessível.

**Non-Goals:** Animar o grafo vivo, padrões `visual`, coordenadas ou CSS arbitrários, edição do grafo, áudio e cronologia livre por keyframes.

## Decisions

1. **Operações semânticas, DSL v1 aditiva.** `ocultar`, `enquadrar`, `enquadrar-tudo`, `comentar` e `remover-comentario` descrevem intenção; `revelar` e ocultação aceitam fade opcional. Manter os campos existentes sem mudança é preferível a substituir o roteiro por outra linguagem ou expor transformações geométricas. Documentos novos não funcionarão em versões antigas do validador; atualizar consumidor antes de gerar esses documentos.
2. **Visibilidade explícita por cima da regra existente.** Guardar a última intenção explícita para cada alvo; na ausência dela preservar exatamente a regra legada. Aresta explicitamente ocultada fica oculta até ser revelada, independentemente das extremidades; uma extremidade oculta sempre suprime a aresta sem perder seu estado próprio. Isso evita que mostrar um nó reviva uma aresta ocultada. Um `revelar` cujo alvo é ocultado na mesma cena apenas desfaz a ocultação e não torna o diagrama um bloco de revelação progressiva; sem isso, restaurar um elemento esmaeceria todo o resto durante a cena. Roteiros sem `ocultar` mantêm a regra legada inalterada.
3. **Estado final puro e transições derivadas.** Ampliar a dobra em `roteiro-estado.js` para visibilidade, câmera e comentários, preservando o algoritmo atual de predecessores e o escopo de cada cena. `roteiro.js` interpola entre estados durante reprodução normal; saltos e navegação direta aplicam o estado final. Não redefinir o tratamento de ramos já existente. Cancelar timers e animações na troca de estado e ao desmontar.
4. **Câmera por limites dos alvos.** Calcular enquadramento na geometria renderizada do diagrama, com margem, limites de escala e adaptação ao redimensionamento; não confundir com o zoom do grafo global. A alternativa de aceitar pixels tornaria a DSL frágil em telas diferentes. No caso de elemento oculto, medir sua geometria sem torná-lo interativo; se não houver geometria disponível, manter a visão anterior e informar a limitação sem quebrar a leitura.
5. **Comentários identificados e inertes.** Identificadores únicos e remoção explícita permitem reconstrução; renderizar texto via DOM seguro, sem HTML. A versão textual registra também comentários que depois desaparecem.
6. **Operações simultâneas; ordem resolve conflitos.** Duração limitada e transições pré-definidas evitam uma engine arbitrária. A duração acompanha a velocidade do player, e a reprodução automática espera a maior duração do passo sem encurtar o intervalo existente. A pausa congela a progressão; transições canceladas são finalizadas no estado do passo para evitar quadros obsoletos.

## Risks / Trade-offs

- [Arestas legadas aparecem implicitamente] → Cobrir exemplos existentes e testes de regressão antes de alterar a regra.
- [Zoom pode cortar conteúdo em dispositivos pequenos] → Calcular limites com margem e testar 320 px, resize e zoom do navegador.
- [Ramos e saltos podem apresentar estado inconsistente] → Testar a reconstrução por predecessor, inclusive operações acumuladas e cancelamento de transições.
- [Ocultação pode esconder conteúdo de tecnologias assistivas] → Remover elementos ocultos da interação, manter explicações e comentários na versão estática e respeitar movimento reduzido.

## Migration Plan

Implantar validador e viewer juntos, atualizar guia e exemplos, sem migração de dados existentes. Em rollback, documentos com operações novas precisam ser removidos ou adaptados antes de voltar ao validador antigo; preservá-los, sem sobrescrevê-los automaticamente.
