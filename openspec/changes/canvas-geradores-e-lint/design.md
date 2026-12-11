## Context

`canvas_dsl.py` valida o documento e acumula avisos de qualidade (`ctx.aviso`); `canvas_visuais.py` define padrões visuais e gráficos; o bloco `grafo` resolve nós ao vivo; diagramas têm layout automático. A busca e `busca.vizinhos` dão acesso aos nós e arestas.

## Goals / Non-Goals

**Goals:** menos digitação e menos erro de cópia; documentos irmãos consistentes; pegar erros editoriais antes da entrega.

**Non-Goals:** escrever a explicação pelo agente; gerar o documento inteiro; blocos "mágicos" que se expandem ao gravar (o documento gravado continua DSL explícita).

## Decisions

1. **Gerador devolve blocos, não grava**: o agente vê o resultado, ajusta e compõe. Uma diretiva de expansão na gravação esconderia o conteúdo do agente e complicaria revisões otimistas.
2. **Prefixo de ids** por chamada evita colisão quando o mesmo gerador é usado duas vezes no documento.
3. **`modelo` com marcadores que bloqueiam a gravação**: o esqueleto só é útil se nada sobrar do documento de origem por engano; os blocos `codigo` e `codigo-anotado` ficam isentos (documentam a DSL); o marcador descreve o original ("valor da duração da suíte da wallet") para orientar o preenchimento.
4. **Lint editorial como avisos**, com modo estrito opt-in: não quebra canvases existentes e dá ao agente uma checagem forte antes de entregar. Lista de datas relativas em PT e EN, comparada sobre o texto normalizado da busca; "hoje"/"today" ficam de fora (significam "atualmente") e código inline ou cercado é ignorado. Uma seção conta como ancorada também ao mencionar uma fonte do topo (nome do arquivo ou seu radical) ou um nó de `nos` (id, slug ou título).
5. **"Sustentação" de `verificado`** = o canvas tem ao menos uma fonte ou um nó citado; a checagem por item seria imprecisa sem ligação explícita item→fonte, que a DSL não tem.

## Risks / Trade-offs

- [Avisos editoriais demais em canvases antigos] → só aparecem quando o canvas é gravado ou validado; `kg canvas verificar` não os recalcula.
- [Gerador `relacoes` produz diagrama poluído em nós muito conectados] → limite de 24 arestas, priorizando tipos específicos sobre `relacionado-a`, com aviso quando há corte.
