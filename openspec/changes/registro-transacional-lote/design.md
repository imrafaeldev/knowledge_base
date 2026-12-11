## Context

`armazenamento.transacao` carrega o grafo, entrega para mutação e grava atomicamente no fim, com trava. `modelo.*` já valida cada operação e levanta `ErroKG`. `servico._confirmavel` trata a confirmação de segredos por chamada.

## Goals / Non-Goals

**Goals:** atomicidade real; todos os erros numa resposta; protocolo "sem ilhas" garantido.

**Non-Goals:** canvases no mesmo lote (armazenamento e trava diferentes; o agente cria o canvas depois com os ids devolvidos); idempotência por chave entre chamadas.

## Decisions

1. **Validação sobre cópia profunda** do grafo: cada operação roda contra a cópia; erros são coletados (a operação que falha é pulada e as seguintes continuam, para achar mais erros), e só se a lista estiver vazia a cópia vira o grafo gravado dentro da mesma transação.
2. **Refs resolvidas na ordem**: um mapa `ref → id` preenchido a cada `criar_no` bem-sucedido; referência a uma criação que falhou gera erro derivado marcado como `consequencia` para não confundir o agente.
3. **Ilhas checadas no fim**, contando arestas do lote e as existentes; `ilhado_permitido` existe para nós-âncora legítimos.
4. **Segredos por operação**: `segredo_confirmado` no lote não vale para todas; cada operação que contém segredo confirmado precisa declarar, mantendo a regra "a confirmação vale só para aquele item".
5. **Limite de 100 operações** para manter a resposta de erro legível e a transação curta.

## Risks / Trade-offs

- [Lote grande segura a trava do grafo] → validação em memória é rápida (milissegundos para 100 operações); o limite protege o pior caso.
- [Duas formas de escrever] → as ferramentas individuais continuam para ajustes pontuais; a skill recomenda o lote ao final da tarefa.
