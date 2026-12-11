---
name: kg
description: Grafo de conhecimento e canvases do workspace. Use antes de explorar código (consultar o que já se sabe), ao terminar uma tarefa (registrar o que aprendeu) e sempre que for explicar algo visualmente (arquitetura, fluxo, investigação, decisão) — o kg guarda a explicação como canvas ligado aos nós do grafo.
---

# kg — conhecimento de tudo que a IA faz

O kg tem duas camadas, ambas versionadas no repositório do kg (`data/<projeto>/`):

- **Grafo**: fatos atômicos e verificáveis (nós) e por que se relacionam (arestas descritas), com fontes com hash e um ciclo de revisão que expira.
- **Canvases**: explicações visuais escritas como uma DSL JSON semântica, ligadas aos nós que explicam, com revisões otimistas entre agentes e detecção de desatualização.

Ferramentas: pelo MCP (`kg_*` e `canvas_*`) ou pela CLI `kg` (todos os comandos aceitam `--json`). O projeto vem de `$KG_PROJETO`, da raiz registrada que contém o diretório atual ou do nome do diretório. Há vários projetos: `kg_projetos` lista, e toda ferramenta aceita `projeto` para ler ou gravar em outro. Registre cada fato no projeto a que ele pertence, não no da sessão por conveniência.

Em hosts que suportam prompts MCP, os fluxos abaixo também vêm prontos como comandos — `/kg-comecar <descricao>`, `/kg-registrar <tarefa>`, `/kg-explicar <assunto>` e `/kg-revisar-canvas <id>` (textos em `skills/kg/prompts/`; o servidor anexa os dados do kg como resources: resultados da busca, itens já gravados, nós citados ou o canvas a revisar).

## Specs e Changes (o que o produto deve fazer)

O grafo guarda fatos observados; requisitos vigentes e propostas ficam em `kg_spec_*` e `kg_change_*`. Leia as specs
antes de mudar comportamento, não reescreva uma spec para combinar com o código e nunca aprove no lugar do usuário.
Contrato, ciclo, conflitos, evidências e orquestração em [`changes.md`](changes.md); os fluxos `kg:explore`,
`kg:propose`, `kg:apply`, `kg:verify`, `kg:archive` e `kg:config` estão em `fluxos/`.

## Fluxo de trabalho

1. **Antes de explorar:** `kg_contexto` com `consulta` (a tarefa em poucas palavras) e `arquivos` (os que vai tocar): uma chamada devolve nós, relações, seções de canvas, `atencao`, `lacunas` e `omitidos`, dentro de `orcamento` (tokens, padrão 3000). Em hosts sem hook de arquivo, consulte também `kg_sobre_arquivo` (CLI: `kg sobre <repo/caminho> [--linhas N-M]`) antes de abrir/editar arquivos citados; no Claude Code, `kg instalar` injeta esse contexto na primeira leitura por sessão. Vá direto às fontes citadas e **confirme nelas** tudo o que vier em `atencao` (suspeito ou vencido; até 15 itens, com `atencaoNaoListados` se houver mais) antes de se apoiar; revalide (`kg_revalidar`) o que usar. `lacunas.termos` e `lacunas.arquivos` mostram o que o kg não sabe: registre o que aprender. **Aprofunde** só quando precisar: `kg_mostrar` num id de `nos` ou `omitidos` de natureza `no` (detalhes e relações completas; para `omitidos` de natureza `canvas`, `canvas_obter`), `kg_vizinhos` para andar além dos vizinhos diretos, `kg_buscar` para outra pergunta ou mais resultados, `canvas_obter` numa seção de `secoes`, ou um `orcamento` maior se `omitidos` tiver o que importa.
2. **Ao explicar algo:** procure um canvas existente (`canvas_listar` com `no`, ou `canvas_buscar`). Se existir, atualize-o; se não, crie um (veja abaixo). Entregue a URL de `canvas_abrir`; para publicar fora do kg (PR, ticket), use `canvas_exportar` em `md`.
3. **Ao terminar:** registre o conhecimento não trivial **num único lote atômico** (`kg_registrar`): todos os `criar_no` (sempre com fonte) e `ligar` (com descrição de *por que* e *como*) de uma vez, com `tarefa` e `por` no próprio lote. Um nó novo pode ser ligado antes de existir com `ref` (`"$limite"` em `criar_no`, usado como `destino` do `ligar`). O lote valida tudo antes de gravar: se algo falhar, nada é gravado e a resposta traz **todos** os erros com o caminho (`operacoes[2].fontes[0]`) — corrija e reenvie. Nó novo sem aresta nenhuma falha com `NO_ILHADO` (declare `ilhado_permitido` só para âncoras legítimas). `simular: true` confere sem gravar. Ajustes pontuais continuam com `kg_adicionar_no`/`kg_atualizar_no`/`kg_ligar`. Dê `apelidos` aos nós que alguém buscaria por outro nome (veja abaixo). **Mediu algo** (duração, contagem, taxa)? Registre também: `kg_medir` com métrica do catálogo (`kg_metricas`), valor, data, ambiente e fonte — o número fica consultável (`kg_medicoes`: séries com último, variação e melhor) e alimenta gráficos vivos de canvas sem redigitar.

```json
{"operacoes": [
  {"op": "criar_no", "ref": "$limite", "tipo": "regra-negocio", "titulo": "Limite diário de saque",
   "resumo": "O saque diário tem limite por usuário.", "fontes": ["conversa:limite"]},
  {"op": "ligar", "origem": "servico:enginex-wallet", "tipo": "aplica-regra", "destino": "$limite",
   "descricao": "O serviço limita o saque diário."}
], "tarefa": "IE-900", "por": "claude"}
```
4. **Ao encerrar a tarefa:** dossiê → síntese → encerrar (veja "Encerrar a tarefa" abaixo). O andaime da investigação vira poucos nós duráveis. Se a sessão mexeu em código e **nada de valor foi descoberto**, declare o fim com `kg_nada_a_registrar` e o motivo — é isso que o ambiente espera quando a cobrança de parada aparecer (ela traz o `host` e a `sessao` para repetir na declaração).

## Extração estrutural

Ao começar a trabalhar num repositório, rode `kg_extrair` com `repo: ["<repo>"]` (CLI: `kg extrair --repo <repo>`). Ela mantém no grafo os endpoints, tabelas e eventos do código (tag `extraido`), ligados ao serviço por `expoe`, `persiste-em`, `publica` e `consome`, e responde sem varrer o código perguntas como "quem consome este evento?" (`kg_vizinhos` do `evento:<topico>`). É idempotente e não reescreve nada escrito por agentes. Se o projeto não tiver `extracao` no schema, ela só diz como configurar: não invente a configuração, isso é do usuário.

- `naoInterpretados` lista rotas e tópicos montados por expressão (arquivo e linha): se importarem para a tarefa, registre-os à mão.
- Nós `extraido` são reescritos a cada extração. Para enriquecer um deles (regras, detalhes, apelidos de negócio), **adote-o**: `kg_atualizar_no` com `remover_tags: ["extraido"]` e o seu conteúdo. Daí em diante a extração só acrescenta fontes e arestas.

## Duplicatas: atualize em vez de recriar

Antes de criar um nó, busque se o fato já está no grafo. O kg compara o nó novo com os existentes do mesmo tipo (e `conceito`↔`pesquisa`↔`decisao`) pelo título, apelidos e resumo:

- **`NO_PROVAVEL_DUPLICADO`** (similaridade ≥ 0.85): nada foi gravado. Leia os `candidatos` do erro com `kg_mostrar` e, se for o mesmo fato, **atualize o existente** (`kg_atualizar_no`: acrescente fontes, `apelidos` com o seu título e o que for novo). Só se for outro fato, repita a criação com `distinto_de: ["<id>"]` e uma `nota` dizendo a diferença (outro serviço, outra medição, outro dia). Não contorne trocando o título;
- **aviso com `possiveisDuplicatas`** (0.6 a 0.85): o nó foi criado. Confira os candidatos; se for o mesmo fato, funda (abaixo);
- **`possiveisDuplicatas` em `kg_mostrar`** (≥ 0.75, calculado na leitura): corrija na hora. Mesmo fato → `kg_fundir`; fatos diferentes → `kg_atualizar_no` com `distinto_de` e `nota` (não revalida; o par deixa de ser apontado). `kg_manutencao` com `duplicatas: true` lista todos os pares do grafo;
- **fusão:** `kg_fundir` com `manter` (o nó mais completo ou mais citado) e `absorver`. As arestas passam ao mantido (as equivalentes são mescladas), fontes, tags e apelidos são somados (o título absorvido vira apelido), o absorvido fica `obsoleto` com `fundidoEm` e ganha a aresta `substitui`. Conta como revalidação `alterado` do mantido. Um nó mantido pela extração (`extraido`) não pode ser absorvido: funda no sentido inverso;
- **`fundidoEm`** num nó lido: use o nó indicado. Canvases que citam o absorvido ficam `desatualizados` em `kg canvas verificar` ("nó fundido: A → B"): troque a referência e atualize.
## Suspeita propagada

Quando um fato muda, quem depende dele fica `suspeito` com a divergência `dependencia: <id>` (e as arestas que o tocam também). Isso acontece ao revalidar um nó como `alterado`/`invalido`, ao atualizar seu conteúdo e quando a fonte dele muda; `relacionado-a` e `parte-de` não passam a suspeita adiante, e só um salto é dado por padrão.

- Ao ler um item `suspeito` por `dependencia: X`, confira X e o próprio item nas fontes antes de se apoiar nele, e revalide o item (`alterado` se ele mudou, o que avisa os dependentes dele; `inalterado` se segue certo).
- Se X ficou suspeito por fonte alterada e você confirmar que ele **não** mudou, revalide X como `inalterado`: as suspeitas que só existiam por causa dele são retiradas sozinhas (`suspeitasRetiradas`). Não revalide os dependentes um a um nesse caso.
- Se X mudou de fato (`causa` diferente de `fonte alterada` em `ciclo.suspeitoPor`), confirmar X depois não libera ninguém: revalide cada dependente que você usar.
- `kg_revalidar` e `kg_atualizar_no` devolvem `suspeitasPropagadas`; `kg_saude` traz `suspeitosPorPropagacao`.
- Um canvas cujo nó citado está suspeito traz `apoioSuspeito` em `canvas_obter`/`canvas_listar` (o `estado` continua `atual`): confira esses nós antes de entregar a explicação.

## Domínio dos nós

Você não precisa classificar: ao criar um nó sem `dominio` (ou ao ligar um nó que ainda não tem), o kg infere o domínio por repositório das fontes, vizinhos, tarefa e texto, e grava `dominioOrigem: "inferido"`.

- A resposta de `kg_adicionar_no`/`kg_ligar` traz `dominioInferido` (com o `motivo`): confira-o; se estiver errado, corrija com `kg_atualizar_no` e `dominio` (vira `declarado` e a inferência nunca mais o troca). Se vier `dominioSugerido` (sinais empatados, ou repositório e tarefa em conflito sem vitória clara), o nó ficou sem domínio: escolha entre os candidatos, ou nenhum.
- Se você sabe o domínio, informe `dominio`: ele sempre prevalece. Se o nó não pertence a nenhum, use `sem_dominio: true` (em `kg_adicionar_no` ou `kg_atualizar_no`): a escolha fica gravada (`dominioOrigem: "nenhum"`) e a inferência não a desfaz.
- `kg_mostrar` de um nó sem domínio traz `dominioSugerido` (sem gravar nada). Classificar não revalida o nó nem propaga suspeita.
- `kg_manutencao` com `inferir_dominios: true` (CLI: `kg manutencao --inferir-dominios`) classifica em lote os nós sem domínio e devolve `classificados` e `semClassificacao`; revise os `classificados` de menor `confianca` e trate os `semClassificacao` à mão.

## Tipo das relações

Evite `relacionado-a`: escolha o tipo que diz a natureza da ligação (`persiste-em`, `publica`, `consome`, `chama`, `aplica-regra`, `decidido-por`...). A resposta de `kg_ligar` traz `sugestoesTipo` e, se você usou `relacionado-a` havendo candidato forte, um `aviso`. Em `kg_mostrar` e `kg_vizinhos`, arestas `relacionado-a` com `tipoSugerido` podem ser corrigidas ali mesmo:

- **aceite a sugestão só se a descrição da aresta confirma** o tipo; a sugestão é heurística e pode errar. Com `inverterSugestao`/`inverter: true`, o tipo vale no sentido oposto: ligue na direção contrária em vez de retipar;
- troque o tipo com `kg_retipar` (`id` da aresta e `tipo` novo): descrição, fontes e histórico são preservados (suspeita e prazo de revisão também: retipar não revalida). Não apague e recrie a aresta;
- `kg_saude` mostra `proporcaoGenerica` e `genericasCorrigiveis`.

## Busca

`kg_buscar` procura em **nós e canvases** num ranking só, por relevância. Tolera plural (`wallets`), prefixo (`notif`) e erro de digitação (`walet`), e ignora acentos e maiúsculas. Ela devolve `{resultados, termosAusentes, parcial, total}`:

- cada resultado tem `natureza` (`no` ou `canvas`), `trecho` (o pedaço que casou, com os termos entre `«»`) e `link`;
- canvases trazem em `secoes` as seções que casaram, cada uma com seu `link` (`#c=<id>&secao=<secao>`). Leia direto essa seção com `canvas_obter` e `secao` (uma ou várias) em vez do canvas inteiro;
- `parcial: true` significa que nenhum resultado tem todos os termos. `termosAusentes` diz quais termos não existem em lugar nenhum: troque-os por sinônimos ou procure no código;
- `natureza: ["no"]` restringe a nós; os filtros `tipo`, `repo`, `status` e `dominio` também deixam os canvases de fora.

**Pergunta em linguagem natural?** Use `modo: "auto"`: quando a busca léxica é parcial ou tem termos ausentes, o kg acrescenta a camada semântica (associações aprendidas do corpus e, quando configurados, embeddings de `KG_EMBEDDINGS_CMD`/`KG_EMBEDDINGS_URL`) e cada resultado traz `motivo` (`lexico`, `semantico` ou `ambos`), `similaridade` e os `termosAssociados` que levaram a ele. Sem `modo`, a busca é a léxica de sempre.

**Utilidade e telemetria local:** leituras, referências posteriores na mesma sessão e termos de busca ausentes são agregados em `data/<projeto>/.uso/uso.json`, sem envio remoto e com retenção de 180 dias. `KG_TELEMETRIA=0` desliga a gravação. Marque um item com `kg_util` (`util`, `inutil` ou `enganoso`) e um motivo; a avaliação não altera o grafo. Se estiver enganoso, confira a fonte e revalide (`kg_revalidar`). `kg_pendentes` desempata por usos recentes; `kg_saude` mostra mais usados, itens sem leitura em 90 dias, candidatos à obsolescência e lacunas frequentes. O reforço de uso no ranking fica desligado até configurar `busca.reforcoUso` no schema.

**Apelidos:** o kg gera sozinho os de alta precisão: quando o título muda, o anterior vira apelido (`apelidosOrigem: titulo-anterior`; correção de digitação não vira); siglas explícitas no título ("Know Your Customer (KYC)") e a expansão de siglas do léxico ("AML" → "Anti-Money Laundering") entram na criação e na atualização. Apelido removido com `remover_apelidos` não volta a ser gerado (fica em `apelidosRejeitados`). Além disso, a resposta de `kg_adicionar_no`, `kg_atualizar_no` e `kg_mostrar` traz `apelidosSugeridos`, com o motivo: traduções PT↔EN do léxico embutido e — quando uma busca da mesma sessão não achou um termo e você chega ao nó que procurava — o termo ausente ("termo ausente na busca desta sessão"). Aceite só o que procede, enviando `apelidos`: um apelido errado pesa como título na busca. Sinônimos que valem para o projeto inteiro (carteira = wallet) são **mantidos por agentes**: `kg_sinonimos` (CLI `kg sinonimos listar|adicionar|remover`) edita grupos de 2 a 12 termos de uma palavra no `schema.json` dos dados, e a busca expande os grupos; `kg manutencao --sinonimos` propõe grupos minerados dos apelidos (pares traduzidos presentes em 3+ nós), sem aplicar.

## O que mudou (diário)

Toda escrita entra no diário do projeto (um evento por item, com autor, sessão e tarefa; só nomes de campos). **Ao começar uma sessão, veja `kg_mudancas` com `desde` da sua última sessão** (CLI: `kg mudancas --desde 2d --json`; padrão 7 dias): o que outros agentes criaram, alteraram ou revalidaram evita refazer trabalho. Filtre por `dominio`, `tarefa` ou `por`. Itens com `removido: true` já não existem; os demais você pode abrir com `kg_mostrar`. O diário é só leitura para você: o kg o escreve sozinho.

## Autoria e sessão

- Toda escrita exige autor: `por` ou `$KG_AGENTE` (a instalação já define por host). Em `AUTORIA_AUSENTE`, a configuração está errada: informe `por` com o nome do seu agente ou peça para definir `KG_AGENTE`; não grave como outro agente.
- O kg registra a sessão sozinho (o servidor MCP gera uma por processo): não a invente. `kg_sessao` (sem `id`, a sua) lista o que uma sessão criou, atualizou ou revalidou; use-o para conferir ou desfazer o que gravou.
- Nós guardam a autoria em `origem` e arestas em `procedencia`. `kg_buscar` e `kg_pendentes` aceitam `por` (itens escritos por esses agentes); `kg_saude` traz `porAgente` e `semAutoria`.
- **Código não commitado:** se a resposta de uma escrita trouxer em `avisos` uma fonte em código não commitado (`naoCommitado: true`), diga ao usuário que o fato se apoia em código que pode não chegar ao repositório. Depois do commit, `kg verificar-fontes` tira a marcação. Um aviso de fonte ignorada pelo git significa que o arquivo nunca irá para o repositório. Prefira citar código já commitado quando houver.

## Segredos: confirmação explícita

Informação relevante e não secreta continua sendo registrada automaticamente. **Segredos** (senhas, tokens, códigos OTP/2FA, chaves privadas, recovery codes, conteúdo de `.env` com valores) **não são gravados sem perguntar antes**:

1. Pare e faça ao cliente uma pergunta de sim/não, específica para aquele segredo e aquele destino (nó, aresta ou canvas). Antes dela, diga se o kg é versionado, compartilhado ou sincronizado e que o segredo pode permanecer em histórico, diffs e backups mesmo se for removido depois.
2. Versionamento e sincronização são riscos a informar, não motivo para negar. Com um sim claro, grave com `segredo_confirmado: true` (CLI: `--segredo-confirmado`); sem confirmação, não grave e remova o valor.
3. A confirmação vale só para aquele item: autorização genérica ou anterior não cobre outros segredos; peça de novo a cada um.
4. Nunca ponha o valor na pergunta, no prompt, em logs, resumos ou fontes, e não peça que o cliente o cole de novo. Dados pessoais não secretos seguem o bom senso.
5. O kg recusa por padrão o que parece segredo (nada é gravado e o erro explica o caminho); `kg validar` apenas avisa sobre o que já foi guardado.

## Tarefa

Se houver uma tarefa em andamento (ticket, issue, mudança do OpenSpec ou um nome que o usuário deu), use o mesmo identificador em tudo que gravar:

- `kg_adicionar_no` e `kg_atualizar_no` com `tarefa: "<id>"` (CLI: `--tarefa <id>`). O kg grava a tag `tarefa-<id>` (minúscula, sem acento), sem apagar as outras tags. Ao reaproveitar um nó existente na tarefa, chame `kg_atualizar_no` só para acrescentar a tarefa.
- Canvases: inclua `"tarefa-<id>"` em `tags` do documento.
- `kg_buscar` e `kg_pendentes` aceitam `tarefa` para ver só o que pertence a ela. O visualizador tem a seção "Tarefa" nos filtros, que mostra só os nós (e as arestas entre eles) da tarefa escolhida.
- A página `tarefa.html?t=<id>` reúne o trabalho; `tarefa.html` lista todas as tarefas.
- Sem tarefa em andamento, não invente uma: não marque.
- A primeira gravação com a tarefa a registra como `aberta`. Gravar numa tarefa já `encerrada` funciona, mas devolve um aviso: se o trabalho é uma continuação, use uma tarefa nova (ex.: `<id>-2`).

### Ligar nós, canvases e specs à tarefa

Uma tarefa tem N nós, N canvases e N specs. O que você grava com `tarefa` já entra nela; para ligar algo que já existia (um nó de outra tarefa, um canvas, a spec que a tarefa implementa), use `kg_tarefa_vincular` com `tarefa` e `nos`, `canvases` e/ou `specs` (capacidades vigentes, ex.: `reporting/periodos-parciais`); `remover: {nos, canvases, specs}` desliga. Nada é gravado se um item não existe: corrija todos os `erros` e reenvie.

### Encerrar a tarefa

Quando a tarefa termina (PR aberto, investigação concluída, decisão tomada), consolide o que ela deixou no grafo:

1. **Dossiê:** `kg_tarefa_dossie` com `tarefa` (CLI: `kg tarefa dossie <id> --json`). Ele lista os nós da tarefa por tipo; `candidato: true` marca `pesquisa`/`conceito` que só se ligam dentro da tarefa (ou por `relacionado-a` para fora); `referenciadoDeFora` e `motivo` dizem por que um nó deve ficar. Traz também os canvases da tarefa e as fontes reunidas. Não grava nada.
2. **Síntese:** escreva você mesmo uma `decisao`, um `fluxo` ou um `conceito` que resuma o que se aprendeu (título, resumo autossuficiente, detalhes com números e conclusões). Absorva só o andaime (hipóteses, medições parciais, passos); o que outros nós usam, as decisões e o que vale por si fica.
3. **Encerrar:** `kg_tarefa_encerrar` com `tarefa`, `sinteses: [{tipo, titulo, resumo, detalhes, fontes?}]` e `absorver: [ids]` (ou `{id, sintese}` quando houver mais de uma síntese). Use `simular: true` antes para conferir. Numa única escrita, o kg cria a síntese com as fontes dos absorvidos, redireciona as arestas deles para ela, marca-os `obsoleto` com `consolidadoEm` e registra a tarefa como `encerrada`. Se um absorvido é usado de fora por aresta específica, nada é gravado e o erro (`ABSORCAO_REFERENCIADA`) indica o nó e a aresta: tire-o de `absorver`.
4. Se a resposta listar `canvasesQueCitamAbsorvidos`, troque nesses canvases as citações pela síntese (`canvas_atualizar`). Se avisar que a síntese ficou sem arestas, ligue-a.
5. Ao concluir, publique o relatório Markdown de `kg_tarefa_relatorio` no PR.

Absorvidos saem da busca e da vizinhança (como obsoletos); `kg_mostrar` de um absorvido traz `redirecionaPara` com a síntese, e a síntese traz `absorveu`. Para reler o material original, busque com `incluir_obsoletos`. Sem nada a absorver, encerre só com `tarefa`.

## Canvas: quando e como

Crie um canvas quando a resposta ganha com estrutura visual: composição de um sistema, ordem de mensagens, causa e efeito, estados, decisão condicional, antes/depois, comparação, evolução, código que sustenta uma afirmação. Para perguntas longas ("do conceito aos edge cases"), use uma **coleção deep**.

Planeje antes da DSL, sem expor raciocínio privado:

- **Pergunta do leitor** e **resposta** em uma frase que já ensina algo.
- **Relação decisiva** (parte/todo, transformação, contraste, causa, condição, tempo, dependência) → escolha o padrão visual por ela, não por variedade.
- **Medidas que variam** (comparação, tendência, parte do todo, correlação, distribuição) → `visual` com `barras`, `linhas`, `area`, `pizza`, `dispersao` ou `histograma`, sempre com `unidade` e valores conferidos.
- **Exemplo concreto** vindo das fontes, ou marcado como ilustração.
- **Leitura:** o que ver primeiro; 3 a 8 expressões em `semantica.termos`.

Regras do documento:

- Só a DSL do guia [`canvas.md`](canvas.md). Nunca HTML, CSS, JS, SVG livre ou coordenadas. O layout é do kg.
- `nos` liga o canvas aos nós do grafo que ele explica; `fontes` usa a mesma notação das fontes dos nós (`codigo:<repo>:<caminho>:N-M`, `doc:...`, `pesquisa:...`, `conversa:...`).
- `procedencia` (`verificado`, `inferido`, `hipotetico`) só conforme a evidência. Ausência não é verificação. Posições de `matriz`/`espectro` são conceituais (0 a 1) e devem ser justificadas.
- **Não digite o que o kg já sabe:** para dados do grafo, números e documentos irmãos use `canvas_gerar` (CLI `kg canvas gerar`): `nos` (tabela e recorte dos nós), `relacoes` (diagrama das relações de um nó), `dados` (tabela e gráfico a partir de linhas numéricas com `unidade`), `linha-tempo-tarefa` (criação e revalidações de uma tarefa) e `modelo` (esqueleto de um canvas existente para um documento irmão). Ele devolve blocos válidos, sem gravar: inclua-os no documento, ajuste o texto e grave. Veja [`canvas.md`](canvas.md#geradores-de-blocos-canvas_gerar).
- Use o menor conjunto de blocos que resolve a pergunta. Seções separam perguntas distintas. A explicação central fica visível sem cliques.
- Para orientar quem está chegando a um domínio, mantenha uma trilha de leitura por domínio, em vez de criar canvases de roteiro separados. Use o campo `trilha` descrito em [`canvas.md`](canvas.md#trilhas-de-leitura) e acrescente canvases centrais conforme o conhecimento crescer.

## Erros e revisões

- Um erro traz `codigo`, `caminho` e `dica`. Corrija só o ponto indicado; não regenere blocos válidos. Use `canvas_validar` para testar sem gravar; avisos editoriais (`nivel: "editorial"`) não bloqueiam a gravação.
- **Leitura econômica (o padrão ao reler):** `kg_mostrar` e `canvas_obter` sempre devolvem `etag` do conteúdo gravado. Antes de reler o que você já leu, passe o etag em `se_diferente_de`: se nada mudou, a resposta é só `{inalterado: true, etag}` (canvas acrescenta `revisao`) — economize contexto. Precisa de menos? `campos: ["titulo","resumo","fontes"]` projeta só o essencial, `formato: "compacto"` omite `ciclo.historico` e volumes de sistema, `max_caracteres` corta `detalhes` e textos longos, e listagens (`kg_buscar`, `kg_pendentes`, `canvas_listar`, `kg_vizinhos`) paginam por `limite`/`cursor` (`proximoCursor` continua na mesma ordem; `grafoAlterado: true` avisa que o grafo mudou desde a primeira página).
- `canvas_atualizar` exige a `revisao` atual. Em `CANVAS_REVISAO_CONFLITANTE`, o erro traz o `resumo` do que mudou desde a sua revisão e os `autores` intermediários: veja o diff completo com `canvas_diff` (`de` = sua revisão, `para` = a atual), reaplique sua mudança sobre a versão atual e envie a nova revisão. Nunca apague o trabalho de outro agente.
- O patch troca campos de topo inteiros (`blocos`, `secoes`, `semantica`…); `null` remove um campo opcional.
- Canvas `desatualizado` (fonte ou nó mudou): confira as divergências, ajuste o conteúdo e atualize com `revisar: true`.

## Coleção deep (N1/N2/N3)

1. Crie o **índice** (`documentacao.papel: "indice"`, `estado: "rascunho"`) com pedido, as 7 etapas, fontes examinadas, alegações qualificadas, capítulos e o plano de páginas.
2. Crie as **páginas** uma a uma (`papel: "pagina"`, `indice`, `pagina`, `nivel`), no mínimo uma por nível: N1 fundamentos, N2 funcionamento, N3 implementação, trade-offs e edge cases.
3. Registre ligações (`aprofundar`, `prerequisito`…), cobertura das perguntas e as verificações (`estrutural`, `tecnica`, `editorial`, `navegador`). A verificação `navegador` só é aprovada depois de abrir a coleção no navegador.
4. Acompanhe com `canvas_deep`. Para revisar, reenvie o envelope com `estado: "revisado"`; o kg confere tudo e registra as revisões das páginas. Uma edição posterior deixa a coleção como "revisão desatualizada".

Alegações: `observada` cita fonte examinada ou nó do grafo; `inferida` tem base ou justificativa; `incerta` e `hipotetica` dizem a lacuna. Sem browser, budget ou evidência suficiente, mantenha rascunho e registre a lacuna.

## Revisão antes de entregar

- **Troca de título:** se trocar o assunto e a página continuar igual, falta conteúdo específico.
- **Sem cliques e sem cor:** a tese e a relação estão visíveis e compreensíveis por rótulos e texto?
- **Fidelidade:** toda relação, data e conclusão tem fonte ou está marcada como inferida/hipotética?
- **Valide com `estrito: true` antes de entregar:** `canvas_validar` com `estrito: true` (CLI `kg canvas validar --estrito`) transforma os avisos editoriais em erros: `verificado` sem fonte, data relativa ("ontem", "hoje"), termo de `semantica.termos` ausente do texto, seção sem nó/fonte, métrica sem unidade e link interno quebrado. Corrija cada um pelo `caminho` e pela `dica`. Marcadores `[[preencher: ...]]` de um `modelo` nunca são gravados: troque todos.
- **Leitura:** se puder, abra o canvas (`canvas_abrir`) em desktop e celular, nos dois temas.
