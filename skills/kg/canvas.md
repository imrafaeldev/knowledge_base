# DSL do canvas (versão 1)

Documento JSON validado antes de gravar. Campos do sistema (`id`, `revisao`, datas, autores, `historico`, `estado`, `divergencias`, `impressoes`) nunca são enviados pelo agente.

```json
{"versao": 1, "titulo": "…", "descricao": "…", "tema": "grafite|papel|forja|ultravioleta|acido|pergaminho|algodao-doce|maresia", "tags": ["…"],
 "nos": ["servico:enginex-wallet"], "fontes": ["codigo:enginex-wallet:internal/withdraw/service.go:4-8"],
 "apresentacao": {"foco": false},
 "semantica": {"termos": [{"texto": "KYC", "papel": "conceito|mecanismo|evidencia|risco|conclusao"}]},
 "blocos": [ … ],
 "secoes": [{"id": "visao", "titulo": "…", "pergunta": "…", "lead": "…", "blocos": [ … ]}],
 "roteiro": {"cenas": [ … ]}, "documentacao": { … }}
```

**Leitura:** o leitor mostra o documento contínuo com um índice de seções (seção atual, progresso e lista com perguntas e leads) e um botão Foco, que exibe uma seção por vez. `apresentacao.foco: true` abre com o Foco ligado; use quando a explicação deve ser seguida passo a passo. `apresentacao.perfil` é legado (`guiado` equivale a `foco: true`) e gera aviso; não envie os dois. Links: `#c=<id>&secao=<id>&foco=1`.

## Trilhas de leitura

Uma trilha é um canvas com introdução normal em `blocos` e `trilha` no topo. Mantenha uma trilha por domínio, com 2–30 passos na ordem recomendada:

```json
{"trilha": {"publico": "iniciante", "dominio": "carteira", "passos": [
  {"id": "fluxo", "canvas": "saque-com-kyc", "secao": "fluxo", "porque": "Entenda o caminho principal.", "minutos": 5},
  {"id": "regra", "no": "regra-negocio:saque-exige-kyc-aprovado", "porque": "Depois veja a regra.", "minutos": 3}
]}}
```

`publico` é `iniciante`, `intermediario` ou `avancado`; `dominio` é opcional e deve existir no schema. Cada passo requer `id` e `porque` (até 280 caracteres), exatamente um `canvas` ou `no`, e `minutos` opcional (1–120). `secao` só vale para canvas. Referências são verificadas ao gravar; não aponte para outra trilha nem para nó obsoleto. `canvas_list` também mostra as trilhas que usam um nó; canvases referenciados mostram `trilhasReferenciando`. `kg_maintenance` (que verifica os canvases) sinaliza passos removidos/obsoletos e a lista marca canvases-alvo desatualizados sem invalidar a trilha. No visualizador, abra a trilha pelo painel ou por `#t=<id>&passo=1`; o condutor guarda o último passo no navegador.

Todo bloco tem `id` (`[a-z0-9][a-z0-9_-]{0,63}`, único no documento, inclusive em filhos) e `tipo`; opcionais: `titulo`, `importancia` (`primaria|secundaria|apoio`), `composicao` (`auto|linha|grade|pilha|foco|dividida|assimetrica`), `densidade` (`compacta|confortavel|espacosa`), `span` (1–4).

## Blocos do núcleo

| tipo | campos |
|---|---|
| `markdown` | `texto` (Markdown sanitizado) |
| `cabecalho` | `texto`, `nivel?` 1–4 |
| `destaque` | `titulo`, `subtitulo?`, `texto?` |
| `aviso` | `texto`, `variante?` `info|sucesso|atencao|perigo` |
| `lista` | `itens` (textos), `ordenada?` |
| `checklist` | `itens` `[{id, rotulo, detalhes?}]` (até 100; marcação só no navegador) |
| `tabela` | `colunas`, `linhas` (mesma largura), `legenda?` |
| `codigo` | `codigo` (texto inerte), `linguagem?`, `arquivo?` |
| `metrica` | `rotulo`, `valor`, `variacao?`, `contexto?`, `tendencia?` `alta|baixa|estavel` |
| `cartoes` | `itens` `[{titulo, texto?, rotulo?, no?}]` — `no` abre o nó no grafo |
| `etapas` | `itens` `[{titulo, texto?}]` |
| `comparacao` | `colunas` (2–4) `[{titulo, itens?, texto?, destaque?}]` |
| `abas` | `abas` (2–8) `[{id, titulo, blocos}]` |
| `sanfona` | `itens` `[{id, titulo, blocos}]` |
| `arvore` | `raiz` `{rotulo, detalhes?, filhos?}` |
| `grade` | `blocos` (1–12), colunas calculadas pela largura |
| `grafo` | `nos` (ids do kg), `profundidade?` 0–2, `relacoes?` — recorte vivo, com status atual |
| `diagrama` | `nos` `[{id, rotulo, natureza?, grupo?, importancia?, no?, detalhes?, procedencia?}]`, `arestas` `[{de, para, id?, rotulo?, procedencia?}]`, `direcao?` `LR|TB`, `distribuicao?` `camadas|grupos` |
| `visual` | `padrao`, `dados`, `titulo?`, `importancia?`, `apresentacao?` `{densidade?, enfase?}` |

## Padrões do bloco `visual` (escolha pela pergunta)

Entidades: `{id, rotulo, detalhes?, procedencia?}`. Relações: `{id, de, para, rotulo?, detalhes?, procedencia?}`. Ids únicos no visual; relações só entre entidades do mesmo visual.

- `anatomia` — *o que compõe?* `partes` (1–30) com `pai?`, sem ciclos.
- `matriz` — *onde ficam em dois critérios?* `eixos.x/y` `{rotulo, baixo, alto}`, `itens` (1–24) com `x`, `y` em 0..1 (conceituais).
- `maquina-estados` — *quais estados e mudanças?* `estados` (1–24, no máximo um `inicial`), `transicoes` com `rotulo` e `condicao?`.
- `vista-explodida` — *quais camadas?* `camadas` (2–12) com `partes` (até 30 no total).
- `sequencia` — *quem fala com quem, em que ordem?* `participantes` (2–12), `mensagens` (1–48) com `rotulo` e `natureza?` `pedido|resposta|evento`; a ordem é a da lista.
- `causa-efeito` — *por que acontece?* `fatores` com `natureza` `causa|efeito`, `ligacoes` sem ciclos.
- `espectro` — *como variam numa dimensão?* `eixo`, `itens` com `posicao` 0..1.
- `antes-depois` — *o que mudou?* `antes` e `depois` `{id, rotulo, itens}`, `mudancas` do antes para o depois.
- `arvore-decisao` — *qual caminho depende de qual condição?* `raiz`, `nos` com `natureza` `decisao|resultado`, `ramos` com `rotulo`; um pai por nó, decisões com 2+ saídas.
- `fluxo-dados` — *de onde vêm e para onde vão os dados?* `etapas` com `natureza` `origem|transformacao|destino` (ao menos uma origem e um destino), `fluxos` com `rotulo`.
- `codigo-anotado` — *qual trecho sustenta?* `codigo`, `linguagem?`, `arquivo?`, `anotacoes` `{id, inicio, fim, texto}` (linhas base 1, inclusivas, dentro do trecho).
- `linha-tempo` — *o que evolui?* `eventos` com `quando` (rótulo); a ordem é a da lista. Escreva a mudança e a consequência em `detalhes`.

Bom: estados com transições implementadas e condições do código. Ruim: inventar medições, datas ou relações para "completar" um desenho.

## Gráficos estatísticos (bloco `visual`)

Além dos padrões explicativos, `visual` aceita seis gráficos para valores medidos ou inferidos. Todos usam `unidade?` e `procedencia?` por série; o leitor mostra legenda em texto e os dados completos numa tabela.

- `barras` — *como as categorias se comparam?* `categorias` (1–12) e `series` (1–4), cada uma `{id, rotulo, valores, procedencia?}` com um número por categoria. Negativos são aceitos.
- `linhas` — *como a série evolui?* `categorias` (2–24, a ordem é a do eixo horizontal) e `series` (1–6), um valor por categoria. Use para tendência, não para categorias sem ordem.
- `area` — mesma forma de `linhas`, para mostrar volume acumulado ou magnitude ao longo do eixo.
- `pizza` — *qual parte do todo?* `categorias` (1–8), uma única série com valores ≥ 0; a soma precisa ser maior que zero.
- `dispersao` — *duas medidas variam juntas?* `pontos` (1–60) `{id, rotulo, x, y, procedencia?}`, com `eixoX?` e `eixoY?` nomeando as medidas.
- `histograma` — *como os valores se distribuem?* `valores` (1–200 números), `bins?` (1–20), `unidade?` e `procedencia?`; as faixas e contagens são calculadas pelo leitor.

Exemplo:

```json
{"id": "g-latencia", "tipo": "visual", "padrao": "linhas", "titulo": "Latência p95 por mês", "dados": {
  "categorias": ["Jul", "Ago", "Set"],
  "series": [{"id": "p95", "rotulo": "p95", "valores": [120, 104, 96], "procedencia": "verificado"}],
  "unidade": "ms"}}
```

### Gráfico vivo por consulta de medições

`barras`, `linhas` e `area` podem trocar `dados` por `medicoes`: o leitor monta o gráfico com o grafo **atual**, como
o recorte vivo faz com os nós — nova medição registrada aparece na próxima leitura, sem editar o canvas. O bloco tem
exatamente um de `dados` ou `medicoes`; a métrica precisa estar no catálogo (`kg_metrics`) e os `alvos` existir no
grafo na gravação. Procedência `verificado` de fábrica: cada ponto traz a fonte (detalhe "Medições e fontes").

- `medicoes` `{metrica}` obrigatória; opcionais `alvos` (ids de nós), `tarefa`, `ambiente`, `condicoes`, `desde`, `ate`
  (datas ISO) e `agrupar`: `"alvo"` (uma categoria por alvo com o último valor) ou `"data"` (padrão: uma série por
  alvo ao longo dos dias; dia sem medição vira buraco na linha).
- Sem pontos, o bloco mostra um estado vazio que explica a consulta — registre com `kg_measure` e releia.

```json
{"id": "g-suicoes", "tipo": "visual", "padrao": "barras", "titulo": "Duração da suíte por serviço", "medicoes": {
  "metrica": "duracao-suite", "tarefa": "ie-582", "agrupar": "alvo"}}
```

Bom: números conferidos nas fontes, com `unidade` e `procedencia`; poucas séries e categorias. Ruim: inventar valores, misturar unidades na mesma série ou usar pizza para partes que não somam um todo.

## Roteiro (narrativa animada sobre um `diagrama`)

```json
{"roteiro": {"cenas": [{"id": "saque", "titulo": "Um saque", "passos": [
  {"id": "p1", "explicacao": "O cliente pede o saque.", "operacoes": [
    {"op": "revelar", "alvo": {"bloco": "fluxo", "no": "cli"}},
    {"op": "transferir", "de": {"bloco": "fluxo", "no": "cli"}, "para": {"bloco": "fluxo", "no": "api"}, "rotulo": "POST"}]},
  {"id": "p2", "explicacao": "…", "operacoes": [
    {"op": "transformar", "alvo": {"bloco": "fluxo", "no": "api"}, "estado": "ativo|sucesso|atencao|erro|concluido|ocioso"},
    {"op": "focar", "alvo": {"bloco": "fluxo", "aresta": "api->svc"}},
    {"op": "explicar", "texto": "…", "procedencia": "inferido"},
    {"op": "ramificar", "opcoes": [{"rotulo": "aprovado", "passo": "p3"}, {"rotulo": "pendente", "passo": "p4"}]}]}]}]}}
```

Alvos apontam nós ou arestas de um bloco `diagrama` (arestas sem `id` usam `de->para`).

### Coreografia: ocultar, enquadrar e comentar

Operações que dirigem a câmera, tiram elementos de cena e anotam o diagrama sem alterá-lo. Exemplo (diagrama `pedido` com nós `api`, `fila`, `legado`):

```json
{"id": "p1", "explicacao": "A integração legada sai de cena; a API recebe o pedido.", "operacoes": [
  {"op": "ocultar", "alvo": {"bloco": "pedido", "no": "legado"}, "transicao": "fade", "duracao_ms": 300},
  {"op": "comentar", "id": "nota-api", "alvo": {"bloco": "pedido", "no": "api"}, "texto": "Ponto de entrada", "transicao": "fade"}]},
{"id": "p2", "explicacao": "Aproxima a API e a fila.", "operacoes": [
  {"op": "enquadrar", "alvos": [{"bloco": "pedido", "no": "api"}, {"bloco": "pedido", "no": "fila"}], "duracao_ms": 600},
  {"op": "remover-comentario", "id": "nota-api", "transicao": "fade"}]},
{"id": "p3", "explicacao": "De volta ao todo.", "operacoes": [
  {"op": "enquadrar-tudo", "bloco": "pedido"},
  {"op": "revelar", "alvo": {"bloco": "pedido", "no": "legado"}, "transicao": "fade"}]}
```

- `ocultar {alvo, transicao?, duracao_ms?}` tira o nó ou a aresta da tela, da interação e da leitura por tecnologias assistivas; `revelar` (mesmos campos opcionais) traz de volta. Uma aresta some enquanto qualquer extremidade estiver oculta e volta conforme a própria intenção (uma aresta ocultada explicitamente só volta com `revelar`). Um `revelar` que só desfaz um `ocultar` da cena não esmaece o resto do diagrama.
- `enquadrar {alvos, duracao_ms?}` aproxima um ou mais nós/arestas de **um mesmo** diagrama (padrão 800 ms); `enquadrar-tudo {bloco, duracao_ms?}` mostra o diagrama inteiro ajustado à tela (sem ampliar além do tamanho real). Sem coordenadas: o leitor calcula o quadro pela geometria e pela tela. O quadro vale até outra operação de câmera; sair do roteiro restaura o diagrama completo.
- `comentar {id, alvo, texto, transicao?, duracao_ms?}` põe uma nota junto ao nó ou aresta (texto puro, até 300 caracteres; HTML é exibido literalmente); `remover-comentario {id, transicao?, duracao_ms?}` tira. Ids de comentários são únicos no roteiro e a remoção referencia um comentário da mesma cena. Comentário de alvo oculto fica guardado e reaparece com o alvo.
- `transicao`: `fade` ou `instantanea`; sem ela a mudança é instantânea, como antes. `duracao_ms` (inteiro de 0 a 5000; fade padrão 400) só vale com `"transicao": "fade"`.
- As operações de um passo começam juntas; no mesmo alvo vence a última declarada. A velocidade do player escala as durações; a reprodução automática espera a transição mais longa do passo. Saltos, voltas, ramos e movimento reduzido mostram direto o estado final, e o "Roteiro em texto" descreve ocultações, enquadramentos e comentários.
- **Exportar vídeo**: o player do roteiro tem o botão "Exportar vídeo", que reinicia a cena atual, toca até o fim na velocidade escolhida, grava só o diagrama (1280×720, fundo do tema) e baixa um `.webm`. Tudo no navegador, sem servidor. "Parar gravação" entrega o vídeo parcial; sair do roteiro cancela sem arquivo. Limites: só WebM e sem áudio, a aba deve ficar visível durante a gravação, a duração é a da reprodução real, e cenas que terminam em `ramificar` gravam só o caminho linear. Sem `MediaRecorder` ou WebM no navegador, o botão aparece desabilitado com o motivo.
- **Revisões em conflito:** ao receber `CANVAS_REVISAO_CONFLITANTE`, use `canvas_diff` (`from` = a sua, `to` = a atual) para ver o que o outro agente mudou antes de reaplicar a sua edição; os instantâneos de cada revisão ficam guardados.
- **Exportar para fora do kg**: para publicar o resultado (PR, ticket, Slack), use `canvas_export` com `format: "md"` (opcionais `section` e `baseUrl`; CLI: `kg canvas export <id> --format md [--section <id>] [--base-url <url>]`). O Markdown não tem HTML: textos, tabelas e código seguem como estão; diagramas, padrões visuais e recortes do grafo viram listas de entidades e relações com a procedência, gráficos viram tabela com a unidade, e o fim traz as fontes e os nós citados, com links para o visualizador. Uma seção inexistente devolve erro com a lista de seções. No leitor, o menu "Exportar" tem escopo (documento ou seção atual) e os formatos HTML, SVG, PNG (escala 2×, fundo do tema) e Markdown (o mesmo texto da CLI, pela rota `/canvas/<id>.md`), mais "Imprimir / PDF" (seções abertas, uma por página, tema claro); cada diagrama, padrão visual, gráfico e recorte do grafo tem "Exportar imagem" (PNG ou SVG) no próprio bloco. PNG de documento muito longo (acima de 16 000 px) falha com a sugestão de exportar por seção.

Bom: aproximar a parte que a explicação discute e comentar o porquê. Ruim: usar comentários para conteúdo que pertence a `explicacao` ou ocultar elementos para esconder lacunas.

## Documentação profunda

`canvas_deep` (`id` do índice) devolve o andamento da coleção — índice e páginas N1/N2/N3 — e o que falta para a revisão (`DEEP_REVISAO_INCOMPLETA`, `DEEP_NAO_E_INDICE`).

Índice: `documentacao` com `versao: 1`, `papel: "indice"`, `estado: "rascunho"`, `pedido {resumo, publico?, escopo?, perguntas[{id, texto}]}`, `etapas` (as 7: `descoberta`, `pesquisa`, `modelagem`, `narrativa`, `visual`, `composicao`, `revisao`, cada uma `{id, estado: pendente|concluida|bloqueada, resumo?, lacunas?}`), `fontes [{id, fonte, examinada}]`, `alegacoes [{id, texto, natureza: observada|inferida|incerta|hipotetica, fontes?, base?, nos?, justificativa?, lacuna?, destinos?}]`, `conceitos`, `capitulos [{id, titulo, objetivo?}]`, `paginas [{id, canvas, capitulo, nivel: 1|2|3, titulo, objetivo?}]`, `ligacoes [{id, de, para, tipo: aprofundar|resumir|relacionado|prerequisito}]`, `cobertura [{pergunta, destinos, lacuna?}]`, `revisao {verificacoes [{tipo, estado: aprovada|reprovada|nao-executada, por?, resumo?}], achados [{id, severidade: bloqueante|aviso, motivo, estado: aberto|resolvido, alvo?, resolucao?}]}`.

Página: `documentacao: {versao: 1, papel: "pagina", indice: "<id do índice>", pagina: "<id no plano>", nivel: 1|2|3}`.

Destinos: `{pagina, secao?, bloco?}` ou `{indice: true, secao?, bloco?}`.

## Geradores de blocos (`canvas_generate`)

`canvas_generate` (`generator` + os parâmetros abaixo; CLI: `kg canvas generate <gerador> --json`) devolve blocos DSL prontos e válidos, com ids prefixados por `prefix` (padrão: o nome do gerador), **sem gravar**. Inclua os blocos no documento (`blocos` ou numa seção), junte `nos` e `fontes` devolvidos e grave com `canvas_create`/`canvas_update`. Parâmetros inválidos voltam com `codigo`, `caminho` e `dica`.

| gerador | parâmetros | devolve |
|---|---|---|
| `nos` | `nodes` (1–40 ids), `cards?`, `title?` | `tabela` (título, tipo, resumo, status), `cartoes` opcional e `grafo` com os nós |
| `relacoes` | `node`, `depth?` 1–2, `title?` | `diagrama` com os vizinhos e as arestas (rótulo = descrição; detalhes = tipo e descrição); até 24 arestas, específicas antes de `relacionado-a`, com aviso se houver corte |
| `dados` | `columns` (categoria + séries), `rows`, `unit?`, `chart?` `barras|linhas|nenhum`, `title?`, `sources?`, `provenance?` | `tabela` e `visual` do gráfico; valores das séries precisam ser números (`312`, não `"312 s"`: use `unidade`) |
| `linha-tempo-tarefa` | `task`, `title?` | `visual` `linha-tempo` com a criação e as revalidações dos nós da tag `tarefa-<id>` (até 40 eventos) |
| `modelo` | `canvas` (o id do canvas-modelo) | `topo`, `secoes` e `blocos` do canvas indicado, com os mesmos ids e tipos (sem `prefixo`) e os textos e números trocados por `[[preencher: ...]]`; `nos`, `fontes`, `tags` e `documentacao` não são copiados |

Procedência: itens vindos do grafo levam `verificado` quando o nó ou a aresta tem fonte e está ativo, e `inferido` quando não (com aviso `gerador` para nós suspeitos, vencidos ou obsoletos); em `dados`, `verificado` se houver `sources`, senão `inferido` (ou o `provenance` pedido).

**Marcadores:** um texto com `[[preencher: <descrição>]]` (qualquer campo, exceto blocos `codigo` e `codigo-anotado`) faz a gravação e o `canvas_validate` falharem com `DSL_MARCADOR_PENDENTE`, listando o caminho de cada marcador (em `erros`) e a descrição na dica. Troque todos pelo conteúdo real.

## Inspeção editorial

Além da estrutura, `canvas_create`, `canvas_update` e `canvas_validate` devolvem avisos com `nivel: "editorial"` (`codigo`, `caminho`, `mensagem`, `dica`); eles **não bloqueiam** a gravação:

- `EDITORIAL_VERIFICADO_SEM_SUSTENTACAO`: item com `procedencia: verificado` e o canvas sem `fontes` nem nós citados (o `no` do roteiro não conta).
- `EDITORIAL_DATA_RELATIVA`: "ontem", "semana passada", "recentemente", "yesterday", "last week"... Use a data ou o marco. "Hoje"/"today" e código não contam.
- `EDITORIAL_TERMO_AUSENTE`: termo de `semantica.termos` que não aparece no texto (o destaque é literal).
- `EDITORIAL_SECAO_SEM_ANCORA`: seção, num documento com mais de uma, sem nó, bloco `grafo`, código com `arquivo`, fonte citada no texto, link `#sel=`, menção a uma fonte do topo (nome do arquivo) ou a um nó de `nos` (id, slug ou título).
- `EDITORIAL_METRICA_SEM_UNIDADE`: `metrica` com valor sem unidade e sem `contexto`.
- `EDITORIAL_LINK_INEXISTENTE`: link Markdown `#c=<canvas>&secao=<secao>` ou `index.html#sel=<nó>` para canvas, seção ou nó que não existe.

`canvas_validate` com `strict: true` devolve esses avisos como erro `DSL_EDITORIAL_ESTRITO` (todos em `erros`); use antes de entregar.

## Códigos de erro

`DSL_ESQUEMA_INVALIDO`, `DSL_CAMPO_DO_SISTEMA`, `DSL_ID_DUPLICADO`, `DSL_REFERENCIA_INVALIDA`, `DSL_LIMITE_EXCEDIDO`, `DSL_VERSAO_NAO_SUPORTADA`, `DSL_SEGREDO`, `DSL_MARCADOR_PENDENTE`, `DSL_EDITORIAL_ESTRITO`, `CANVAS_JA_EXISTE`, `CANVAS_NAO_ENCONTRADO`, `CANVAS_REVISAO_CONFLITANTE`, `CANVAS_REVISAO_AUSENTE`, `CANVAS_ID_INVALIDO`, `DEEP_REVISAO_INCOMPLETA`, `DEEP_NAO_E_INDICE`.

Limites: 512.000 bytes, 16 níveis de aninhamento, 200 blocos, 64 itens por coleção salvo limite próprio.
