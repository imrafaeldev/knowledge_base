# Knowledge Base

Este repositório é uma cópia independente do rewrite Rust/React do KG,
originada da branch `rewrite/rust-port` no commit `291bcee`. Os dados dos
projetos e as configurações locais de agentes não foram copiados.

- Backend Rust: `cargo check --workspace --all-targets`
- Interface React: `cd apps/web && npm ci && npm run build`
- Inventário e pendências: `docs/INVENTARIO.md`

A documentação abaixo descreve a implementação Python original e é mantida
como referência histórica; caminhos locais e instruções de execução podem não
se aplicar ao novo repositório.

# KG — referência original

Ferramenta local de grafo de conhecimento em Python, com visualizador offline.
Os dados vivem neste repo em `data/<projeto>/`, com `graph.json` e
`schema.json` versionados (hoje: `data/enginex/`, `data/crm/` e `data/kg/`,
o conhecimento sobre a própria ferramenta).
`knowledge/` guarda o código: o visualizador (`viewer/`) e o `schema.json`
que serve de semente para novos projetos.

O projeto é selecionado por `$KG_PROJETO`, senão pela raiz registrada que
contém o diretório atual (a mais específica), senão pelo nome da raiz das
fontes (`$KG_RAIZ` ou diretório atual), senão `enginex`. Não há fallback
automático para outro projeto.

Vários projetos: `kg projetos` lista os projetos e a raiz das fontes de cada
um; `kg projetos criar <nome> --raiz <dir>` cria `data/<nome>/` com o schema
padrão; `kg projetos raiz <nome> <dir>` registra a raiz (em
`data/<nome>/.raiz`, fora do git, porque o caminho é desta máquina). Pelo MCP,
um só servidor atende todos: `kg_projetos` lista, e toda ferramenta aceita o
argumento `projeto` para ler ou gravar em outro projeto (as fontes resolvem na
raiz registrada dele). Resources `kg://<projeto>/...` são lidos no projeto da
URI. O hook de parada aceita registro ou declaração feitos em qualquer projeto.

Adicione `scripts/kg.py` ao PATH como `kg`. Use `kg buscar termo --json`,
`kg validar` ou `kg servir --host 127.0.0.1`. Para execução explícita, defina
`KG_RAIZ` como a raiz das fontes e `KG_PROJETO` como o projeto em
`data/<projeto>` (`KG_REPO` troca a raiz do repo, usado pelos testes).

`semear` e a resolução de repositórios `enginex-projects/` refletem convenções
do EngineX; para outros projetos, crie os nós manualmente até configurá-los
(copie `knowledge/schema.json` para `data/<projeto>/schema.json`).
O visualizador só lê os dados; `kg servir` escuta em todas as interfaces por
padrão, então use `--host 127.0.0.1` para mantê-lo local. O servidor atende
todos os projetos: a home em `/projetos/` lista cada um (`/<projeto>/`) com vencidos, suspeitos, Changes abertas e
escritas em 7 dias, e `/` segue no projeto padrão (`$KG_PROJETO` ou nome do diretório atual).
A raiz de um projeto (`/<projeto>/`, ou `/` com `$KG_PROJETO`) abre a **tela inicial**: a atividade recente do diário
(escritas por dia em 14 dias, onde e quem escreveu na semana, últimas mudanças com link para o item), pensada primeiro
para o celular. O grafo fica em `index.html`; um endereço da raiz com estado do grafo (`/#sel=…`) vai direto para ele.
O resumo vem pronto do servidor em `GET /inicio.json` (e `/<projeto>/inicio.json`), sem baixar o `graph.json`.

Testes: `python3 -m unittest discover -s tests -p 'test_kg*.py'`.

## Fontes: conferir sem sair do kg

No inspector do grafo e na lista de fontes do leitor de canvases, cada fonte local (`codigo`, `doc`) expande sob
demanda e mostra o trecho citado com numeração de linhas, o estado atual calculado na hora e os links. O servidor serve
isso pela rota só leitura `GET /fonte.json?item=<id>&indice=<n>` (raiz e `/<projeto>/`): o cliente nunca envia um
camininho — apenas o item (nó, aresta ou canvas) e o índice da fonte nele —, o caminho resolvido tem que ficar dentro do
workspace e o trecho é limitado (linhas registradas ± 5 de contexto, no máximo 200 linhas e 64 KB), com o que o detector
de segredos do kg identifica mascarado (`••••`).

- **Estado:** `confere` (hash igual), `movida` (o bloco está em outras linhas, mostradas), `alterada`, `removida`,
  `indisponível` (repositório ausente nesta máquina) ou `nao-local` (pesquisa/conversa, que aparecem só como referência).
- **Editor:** `KG_EDITOR` escolhe o esquema do link "abrir no editor" — `vscode` (padrão), `cursor`, `idea` ou `nenhum`.
- **Remoto:** quando o repositório tem remoto GitHub ou GitLab, o link permanente aponta para o arquivo no commit
  gravado, nas linhas registradas.
- **Restrição de escuta:** a rota só responde com o servidor em 127.0.0.1 (`kg servir --host 127.0.0.1`); em escuta
  ampla ela recusa, salvo `KG_FONTES_REMOTAS=1` — um servidor exposto na rede não vira leitor de código.
- No canvas avulso exportado (sem servidor), as fontes continuam visíveis como texto, sem expansão.

## Conhecimento por arquivo

`kg sobre <repo/caminho> [--linhas N-M]` (MCP: `kg_sobre_arquivo`) consulta nós, arestas e canvases com fontes que citam
o arquivo ou algum arquivo dentro do diretório. O estado das fontes é calculado na hora (`confere`, `movida`,
`alterada`, `removida` ou `indisponivel`), sem escrever no grafo; alterações e remoções vêm com `confirmar: true`.
Com `--linhas`, fontes sobrepostas aparecem primeiro, depois referências ao arquivo inteiro e, por fim, outros trechos.

No Claude Code, `kg instalar --alvos claude` registra `kg sobre --hook` após `Read` e antes de `Edit`/`Write`. O hook
injeta até 12 linhas na primeira ocorrência de cada arquivo por sessão, só quando há conhecimento, e falha em silêncio
para nunca bloquear a ferramenta. `kg desinstalar` remove apenas essas entradas; `kg doutor` informa se o comando
responde. Outros hosts podem chamar `kg_sobre_arquivo` antes de editar.

## Lentes de qualidade (visualizador)

O seletor **Lente** (seção "Visão" da barra lateral, ou "Lente de cor: …" na paleta Ctrl K) troca o que a cor dos nós
representa, sem mexer em layout, filtros, seleção nem dados:

| Lente | O que mostra |
|---|---|
| `tipo` | cor pelo tipo do nó (padrão) |
| `confianca` | status efetivo (ativo, vencido, suspeito, obsoleto) combinado ao nível de consolidação |
| `idade` | dias desde `validadoEm`: 0–7, 8–30, 31–90 e mais de 90 |
| `procedencia` | proporção de fontes `codigo`/`doc` entre as fontes do nó |
| `autor` | último agente que criou ou atualizou (`origem`, senão o `por` do histórico, senão "desconhecido"); até 7 autores têm cor própria |
| `cobertura` | ilhado (sem relações), sem domínio, sem canvas que o cite ou sem apelidos; a cor mostra a lacuna mais grave do nó, mas a contagem e o filtro valem para cada lacuna |

A legenda passa a descrever a lente, com a contagem de nós por faixa; clicar numa faixa filtra a visão (o filtro aparece
entre os filtros ativos, com limpeza rápida). O inspector mostra o valor da lente para o nó selecionado (ex.: "validado há
41 dias"). As faixas de risco (vencido, suspeito, mais de 90 dias, ilhado, sem domínio) têm contorno duplo e uma marca de
exclamação no ícone, além da cor; o status continua na borda do nó. As cores vêm dos tokens `--lente-1..5` de cada tema, verificados em contraste e em distinção entre as faixas de cada lente.
A lente fica na URL: `#lente=cobertura` ou `#lente=confianca&faixa=suspeito`. As faixas são calculadas em
`knowledge/viewer/lentes.js` (funções puras, testadas em `tests/viewer/test_puras.mjs`).

## Briefing de contexto

`kg contexto <consulta> [--arquivo repo/caminho]... [--tarefa id] [--orcamento N] [--json]` (MCP: `kg_contexto`) é o
primeiro passo de uma tarefa: numa chamada devolve o que o kg sabe sobre ela, dentro de um orçamento (tokens
estimados como caracteres/4; padrão 3000, de 500 a 20000). O pacote traz `nos` (forma compacta), `relacoes` (com
descrição), `secoes` de canvas (trecho e link), `atencao` (itens vencidos ou suspeitos, com a fonte a conferir),
`lacunas` (termos sem ocorrência e arquivos que nenhuma fonte cita) e `omitidos` (ids que não couberam, para
`kg mostrar`). `atencao` e `lacunas` ficam fora do orçamento. O ranking combina a busca pela consulta, as fontes que
citam os arquivos (exato 0.8, mesmo diretório 0.4), a tarefa (0.5) e os vizinhos diretos; nós extraídos de código
valem metade e no máximo 5 entram (o resto vira a contagem `extraidosOmitidos`); candidatos da consulta que cobrem menos da metade dos termos ou têm menos de 20% da pontuação máxima só entram na contagem `abaixoDaRelevancia`. É determinístico e só lê.
A montagem é a função pura `kglib.contexto.montar`, reutilizável por hooks de início de sessão.
`python3 tests/apoio/qualidade_busca.py --contexto [projeto] [consulta...]` inspeciona o pacote de dados reais.

## Ciclo opcional de UI (GLM implementa → Muse audita)

Use quando quiser uma auditoria visual independente. Não condiciona a conclusão de tarefas.

```bash
kg ui detectar --texto "..." [--arquivo ...]  # diz se a tarefa altera apresentação visual
kg ui abrir --tarefa <id> --requisitos "..." [--arquivo ...] [--max-ciclos 3]
echo '<relatório do Muse>' | kg ui auditar --tarefa <id> --de-json -
kg ui testes --tarefa <id> --resultado ok|falha
kg ui fechar --tarefa <id>  # saída 0 só com auditoria aprovada + testes ok
```

Agentes (OpenCode, em `.opencode/agents/`): `kg-ui-implementador` (`opencode-go/glm-5.3#max`, implementa,
pode chamar o auditor) e `kg-ui-auditor` (`opencode-go/muse-spark-1.3-contributor#xhigh`, só audita sobre
screenshots reais — edição e subagentes negados por permissão). Dentro do ciclo: sem screenshots não há
aprovação; `bloqueado` nunca aprova; cada correção exige nova auditoria; 3 ciclos (configurável), depois
`pendente`. Lógica em `scripts/kglib/ui_ciclo.py`; testes em `tests/test_kg_ui_ciclo.py`.

## Busca

`kg buscar <termos>` (MCP: `kg_buscar`) procura em nós e canvases (inclusive no texto de cada seção) num ranking
único por relevância, no estilo BM25. A busca não diferencia acentos nem maiúsculas, junta plural e singular em
português e inglês (`wallets` → `wallet`, `notificações` → `notificacao`), aceita prefixo (`notif`) e corrige erros
de digitação (`walet`). Os resultados que têm todos os termos vêm primeiro; quando nenhum tem, a busca mostra os
parciais e diz quais termos não existem.

### Busca semântica (perguntas em linguagem natural)

`kg buscar <termos> --modo <modo>` (MCP: `kg_buscar` com `modo`) escolhe como a busca lida com perguntas que não
casam com os termos do registro — "como o saque é desfeito quando o pagamento falha" não casa com "Estorno de
retirada após recusa do PSP":

- `lexico` (padrão): comportamento atual, resultados idênticos.
- `auto` (recomendado para agentes): usa a busca léxica e só acrescenta a camada semântica quando ela é parcial ou
  tem termos ausentes.
- `hibrido`: sempre funde o ranking léxico com o semântico por ranks recíprocos (RRF, k=60) — escalas diferentes não
  precisam de calibração.

Na camada semântica, cada termo da consulta é expandido pelos **associados do corpus** (NPMI sobre radicais que
coocorrem em nós e seções de canvas; ≥ 0.3, no mínimo 3 coocorrências, até 8 por termo, recalculado quando o corpus
muda — a primeira busca de um processo paga o cálculo; no servidor MCP fica em cache). Quando um provedor de
embeddings está configurado, a similaridade de cosseno com a consulta entra também:

- `KG_EMBEDDINGS_CMD`: comando local que recebe `{"modelo": ..., "textos": [...]}` no stdin e devolve
  `{"vetores": [[...], ...]}` — qualquer ferramenta serve, sem o kg conhecer bibliotecas.
- `KG_EMBEDDINGS_URL` (+ `KG_EMBEDDINGS_MODELO`): endpoint compatível com `/v1/embeddings`. Host fora de
  `localhost`/`127.0.0.1` é recusado sem `KG_EMBEDDINGS_REMOTO=1` — o conteúdo do kg não sai da máquina sem
  consentimento explícito.
- Os vetores ficam em `data/<projeto>/.semantica/<modelo>.jsonl` (fora do versionamento, por hash do texto): só
  documentos novos ou alterados vão ao provedor. Provedor fora do ar ou lento (> 5 s) vira o aviso
  `provedorIndisponivel` e a busca segue só com as associações. `kg semantica aquecer` pré-calcula os vetores;
  `kg semantica situacao` e `kg doutor` mostram provedor e cache.

Cada resultado de uma busca com camada semântica traz `motivo` (`lexico`, `semantico` ou `ambos`) e, quando
semântico, `similaridade` e os `termosAssociados` que levaram a ele. Os filtros valem igualmente para os resultados
semânticos; o visualizador continua na busca léxica (a paridade Python × JS vale para `lexico`).

- `--json` devolve `{resultados, termosAusentes, parcial, total}`. Cada resultado tem `natureza` (`no` | `canvas`),
  `trecho` (o pedaço que casou, com os termos entre `«»`) e `link`; canvases trazem `secoes` com as seções que casaram.
  `--natureza no` restringe a nós.
- **Apelidos:** `--apelido <nome>` (repetível) em `adicionar-no`/`atualizar-no` e `--remover-apelido` dão a um nó
  nomes alternativos (sinônimos, siglas, outro idioma), buscados com o peso do título. Mudar só os apelidos não revalida
  o nó. O kg também **gera apelidos sozinho** (spec modelo, "Apelidos gerados automaticamente"): quando o título muda, o
  anterior vira apelido (`apelidosOrigem: titulo-anterior`; correção de digitação, não); siglas explícitas no título
  ("Know Your Customer (KYC)") e a expansão de siglas do léxico ("AML" → "Anti-Money Laundering") entram em
  `adicionar-no` e `atualizar-no`. Apelido removido não volta (fica em `apelidosRejeitados`).
- **Apelidos sugeridos:** `kg_adicionar_no`, `kg_atualizar_no` e `kg_mostrar` (e as opções `--json` da CLI) trazem
  `apelidosSugeridos`, com o motivo: traduções PT↔EN do léxico embutido (`scripts/kglib/apelidos.py`, ≈150 pares) e
  lacunas de busca — quando uma consulta da mesma sessão MCP não achou um termo e o agente chega ao nó que procurava, o
  termo ausente é sugerido ("termo ausente na busca desta sessão"). Sugestões nunca são gravadas: o agente envia as que
  procedem em `apelidos`.
- **Sinônimos do projeto (mantidos por agentes):** `kg sinonimos listar|adicionar|remover` (MCP: `kg_sinonimos`) edita
  `"sinonimos": [["carteira", "wallet"], …]` no `schema.json` dos dados, atomicamente e com validação (2 a 12 termos, uma
  palavra cada, nenhum termo em dois grupos; o inválido falha sem alterar o arquivo e indica o grupo existente). A busca
  expande a consulta para os termos do mesmo grupo. `kg manutencao --sinonimos` (MCP: `kg_manutencao` com
  `sinonimos: true`) propõe grupos minerados dos apelidos — pares PT↔EN presentes como título/apelido em ao menos três
  nós — sem aplicar nada.
- **Página de busca:** `busca.html?q=<termos>` no visualizador (ou "Ver todos os resultados" na barra lateral e na
  paleta Ctrl+K) mostra os resultados com trechos destacados, facetas (natureza, tipo, domínio, status e tarefa), um
  cartão de destaque para a entidade principal e links que abrem o nó no grafo ou o canvas na seção certa.
- O motor existe em Python (`scripts/kglib/busca.py`) e em JS (`knowledge/viewer/busca.js`); a fixture
  `tests/fixtures/kg_busca.json` verifica que os dois dão os mesmos ids, ordem, pontuação e trechos.
  `python3 tests/apoio/qualidade_busca.py [projeto] [consultas…]` mostra o top 5 sobre os dados reais, para calibrar.

## Tipo das relações

Prefira o tipo mais específico (`persiste-em`, `publica`, `consome`, `aplica-regra`...) a `relacionado-a`. `kg ligar`
(MCP: `kg_ligar`) devolve `sugestoesTipo` (até três candidatos com `confianca` e `motivo`) e um `aviso` quando o tipo
escolhido é `relacionado-a` e há candidato com confiança ≥ 0.6; o tipo pedido é sempre o gravado. A sugestão é
determinística, e a confiança só chega a 0.6 com verbo na descrição (`confianca = 0.5·tipos dos nós + 0.35·verbos da descrição + 0.15·frequência no grafo`; veja
`scripts/kglib/relacoes.py`). Se o verbo indica o sentido oposto, o candidato vem com `inverter: true`.

`kg mostrar` e `kg vizinhos` anotam as arestas `relacionado-a` com `tipoSugerido` e `confiancaSugestao` (calculado na
leitura, nada é gravado). `kg retipar <id-da-aresta> --tipo <novo>` (MCP: `kg_retipar`) troca o tipo preservando
descrição, fontes, proximidade e histórico, e registra a troca no histórico como `alterado` (não revalida: status, divergências e próxima revisão ficam como estavam); falha se a aresta resultante
já existir. `kg saude` informa `proporcaoGenerica`, `genericasCorrigiveis` (+ `genericasInvertidas`, que pedem ligar na direção oposta) e avisa quando a proporção passa de
`relacoes.genericaMaxima` do `schema.json` (opcional, padrão 0.3). `python3 tests/apoio/calibrar_relacoes.py [projeto]`
mostra a distribuição de confiança sobre dados reais.

## Duplicatas e fusão de nós

O kg barra dois agentes que registram o mesmo fato com ids diferentes. Ao criar um nó, ele é comparado com os nós não
obsoletos do mesmo tipo (e entre `conceito`, `pesquisa` e `decisao`): cosseno entre vetores de radicais (título e
apelidos com peso 3, resumo com peso 1, sem palavras funcionais), mais 0.1 se os slugs estão a até 3 edições
(`scripts/kglib/similaridade.py`).

- **≥ 0.85:** a criação falha com `NO_PROVAVEL_DUPLICADO`, sem gravar, com os `candidatos` (id, título, similaridade)
  e a dica de atualizar o existente. Se for outro fato, repita com `--distinto-de <id>` e `--nota` (MCP: `distinto_de`
  e `nota`): a distinção fica em `distintoDe` nos dois nós e o par não volta a ser apontado.
- **0.6 a 0.85:** o nó é criado, e a resposta traz um aviso e `possiveisDuplicatas` (não gravados).
- `kg mostrar` (MCP: `kg_mostrar`) traz `possiveisDuplicatas` (≥ 0.75, calculado na leitura). `kg atualizar-no
  --distinto-de <id> --nota "..."` declara a distinção depois, sem revalidar. `kg manutencao --duplicatas [--limiar N]`
  (MCP: `kg_manutencao` com `duplicatas`) lista os pares prováveis do grafo, do mais similar ao menos.
- `kg fundir <manter> <absorver>` (MCP: `kg_fundir`) funde numa única escrita: as arestas do absorvido passam ao mantido
  (mescladas com as equivalentes, sem duplicar ids; as que ligavam os dois ficam obsoletas), fontes, tags e apelidos são
  somados (o título absorvido vira apelido), o absorvido fica `obsoleto` com `fundidoEm` e ganha a aresta `substitui`.
  Conta como revalidação `alterado` do mantido. O absorvido não é apagado: `kg canvas verificar` marca como
  desatualizado o canvas que o cita (no topo ou em blocos), com a divergência "nó fundido: A → B". Um nó mantido pela
  extração (`extraido`) não pode ser absorvido; funda no sentido inverso.
- A extração estrutural e `kg semear` criam nós sem essa verificação (o id vem do código ou do documento).
  `python3 tests/apoio/calibrar_duplicatas.py [projeto]` mostra os pares por faixa sobre dados reais (use `KG_REPO`
  para rodar numa cópia).
## Suspeita propagada

Quando um nó muda — `kg revalidar` com `alterado` ou `invalido`, `kg atualizar-no` com mudança de conteúdo, ou uma
fonte alterada/removida encontrada por `kg verificar-fontes`/`kg manutencao` — o kg marca como `suspeito` as arestas que
o tocam e os **nós que dependem dele**, com a divergência `dependencia: <id>`. `ciclo.suspeitoPor` registra cada
origem como `{id, causa, em, por?, sessao?}` (causa: `fonte alterada`, `revalidado alterado`, `revalidado invalido` ou
`conteúdo atualizado`); `kg sessao` mostra essas marcações como `suspeitaPropagada`. Nível, sequência estável, próxima
revisão e histórico ficam como estavam (a propagação não é revalidação e não ocupa o histórico). A direção vem de `ciclo.propagacao` no `schema.json` (`{tipo: "origem" | "destino" | "ambos"}`: a
extremidade que fica suspeita quando a outra muda); o padrão é `origem` para `depende-de`, `implementa`,
`aplica-regra`, `decidido-por`, `consome` e `chama`. `relacionado-a` e `parte-de` não passam a suspeita ao vizinho (só a
aresta fica suspeita). `ciclo.profundidadePropagacao` limita os saltos (padrão 1; 0 desliga); itens obsoletos nunca são
marcados. Os dois campos são opcionais e `kg validar` confere tipos e valores.

Só o alarme falso se desfaz sozinho: se a origem ficou suspeita por **fonte alterada** e é revalidada como
`inalterado`, a suspeita que ela causou é retirada e os itens voltam ao status anterior (`ativo` ou `vencido`, conforme
o prazo), sem entrada nova no histórico; quem tem outra divergência continua `suspeito`, e quem já foi revalidado depois
da propagação não é tocado. Se a origem mudou de fato (revalidada `alterado`/`invalido` ou com conteúdo atualizado), um
`inalterado` posterior dela não retira nada: o dependente só sai da suspeita quando é revalidado. `kg revalidar --json`
devolve `suspeitasPropagadas` e `suspeitasRetiradas`; `verificar-fontes` e `manutencao` listam `propagadas`
(`{id, dependencia}`); `kg saude` conta `suspeitosPorPropagacao`. Canvases que citam em `nos` um nó suspeito trazem
`apoioSuspeito` (em `canvas mostrar`/`listar`/`buscar` e no relatório de `canvas verificar`), calculado na leitura, sem
mudar o `estado` nem a revisão; o leitor mostra o selo "apoio suspeito" no cabeçalho com os nós em dúvida.

Migração: nada a converter. Itens que já estavam `suspeito` antes desta versão não propagam a suspeita aos dependentes
até que sua fonte mude de novo (próximo `verificar-fontes`/`manutencao`) ou que sejam revalidados como
`alterado`/`invalido`. Um suspeito antigo que receba suspeita propagada continua `suspeito` mesmo depois da retirada.

## Tarefas

`--tarefa <id>` (MCP: `tarefa`) em `adicionar-no`/`atualizar-no` marca o nó com a tag `tarefa-<id>`; `buscar` e
`pendentes` filtram por ela. No visualizador, a seção "Tarefa" dos filtros mostra só os nós (e arestas) da tarefa. A
skill instrui o agente a marcar tudo que registrar quando houver uma tarefa em andamento.

O visualizador tem `tarefa.html`: sem parâmetro, lista as tarefas de todos os projetos pela atividade mais recente; com
`?t=<id>`, agrega decisões, regras/fluxos, conhecimento, canvases, pendentes e o recorte do grafo. Cada item leva ao
projeto que o contém; `/<projeto>/tarefa.html` continua disponível para consultar um projeto isolado. O cabeçalho do
grafo e o filtro de tarefas levam à página. `kg tarefa relatorio <id>` (MCP: `kg_tarefa_relatorio`) gera o Markdown
que a página copia, com até 30 nós por grupo; a página mostra até 50 e oferece o link para abrir o conjunto no grafo.
Rotas de leitura: `/tarefas.json`, `/tarefa/<id>.json` e `/tarefa/<id>.md` agregam projetos; as mesmas rotas sob
`/<projeto>/` ficam restritas ao projeto.

### Registro e encerramento (consolidação)

O `graph.json` tem a chave de topo opcional `tarefas`: `{<id>: {estado: aberta|encerrada, abertaEm, abertaPor, sessao,
encerradaEm, encerradaPor, sessaoEncerramento, sinteses: [ids]}}`. A primeira gravação de nó ou canvas com uma tarefa
ainda sem registro a abre (`aberta`, com o instante, o autor e a sessão da gravação); gravar com uma tarefa `encerrada` é
aceito e devolve um aviso (em `avisos`) sugerindo uma tarefa nova. Tarefas anteriores a este registro entram como
`aberta` na próxima `kg manutencao` (`tarefasRegistradas`), com `abertaEm` e `abertaPor` do nó mais antigo com a tag;
`kg validar` avisa sobre tags de tarefa sem registro e confere estados, datas, sínteses e `consolidadoEm`.

- `kg tarefa vincular <id> [--no ID] [--canvas ID] [--spec CAPACIDADE] [--sem-no|--sem-canvas|--sem-spec ...] [--simular]`
  (MCP: `kg_tarefa_vincular`): uma tarefa tem N nós, N canvases e N specs. Nós e canvases recebem (ou perdem) a tag
  `tarefa-<id>`; specs vigentes ficam em `tarefas.<id>.specs` do graph.json, sem tocar a spec normativa (que só muda por
  Change). Valida tudo antes de gravar e devolve todos os erros de uma vez (`VINCULO_INVALIDO` com `erros`); idempotente.
  O relatório, a página e o índice da tarefa mostram as specs vinculadas e também as vigentes cujos requisitos citam nós
  da tarefa (`citam`).
- `kg tarefa dossie <id> [--json]` (MCP: `kg_tarefa_dossie`), só leitura: nós da tarefa por tipo (sem os `extraido`),
  com `referenciadoDeFora`, `arestasExternas`, `candidato` (tipo `pesquisa`/`conceito` sem aresta de tipo específico para
  fora da tarefa; `relacionado-a` não impede) e `motivo` de quem fica; `foraDoCaminho` (já absorvidos ou obsoletos); os
  canvases com a tag (`citaCandidatos`) e outros canvases que citam candidatos; e as fontes reunidas, sem repetição.
- `kg tarefa encerrar <id> --de-json <arquivo|-> [--simular] [--json]` (MCP: `kg_tarefa_encerrar`) recebe
  `{"sinteses": [{tipo: decisao|fluxo|conceito, titulo, resumo, detalhes, fontes?, id?, tags?, dominio?, apelidos?}],
  "absorver": [id | {id, sintese}]}` e aplica numa única transação: cria as sínteses com a tag da tarefa e a união das
  fontes dos absorvidos (mais as próprias); copia cada aresta ativa de um absorvido para a síntese (mesmo tipo, direção,
  descrição, fontes e ciclo; arestas iguais se fundem, com as descrições juntas) e torna a original obsoleta; arestas entre
  absorvidos só ficam obsoletas; marca cada absorvido como `obsoleto` com `consolidadoEm: <síntese>` (histórico com autor e
  sessão; sem propagar suspeita, porque o conteúdo não mudou); as suspeitas propagadas por um absorvido (`suspeitoPor`)
  passam a citar a síntese, que pode retirá-las ao ser revalidada `inalterado`; e registra a tarefa como `encerrada`.
  Falha sem gravar nada (`codigo`, `caminho`, `dica`) se um absorvido tem aresta de tipo específico com nó fora da tarefa
  (`ABSORCAO_REFERENCIADA`, com o nó e a aresta), se não é `pesquisa`/`conceito`, é extraído ou é de outra tarefa, ou se
  há absorção sem síntese (`SINTESE_AUSENTE`). Sem `--de-json`, só encerra. Reaplicar o mesmo pedido não muda nada.
  A resposta lista `canvasesQueCitamAbsorvidos` (o encerramento não altera canvases) e avisa se a síntese ficou sem arestas.
- Nós com `consolidadoEm` ficam fora da busca, da vizinhança e de `pendentes` como os obsoletos (`--incluir-obsoletos`
  os traz de volta); `kg mostrar` de um absorvido traz `redirecionaPara` (a síntese) e o da síntese, `absorveu`.
  `kg canvas verificar` lista em `citamConsolidados` os canvases que ainda citam absorvidos (informativo).

## Medições e gráficos vivos

Números medidos (durações, contagens, taxas) são **dados estruturados**, não Markdown solto: cada medição tem métrica,
alvo, valor, unidade, data, ambiente, condições e fonte. Ficam dentro do nó portador (herdam a fonte e a obsolescência),
não vencem e não revalidam o nó.

- **Catálogo** (`kg metricas listar|adicionar`, MCP: `kg_metricas`): `{id kebab-case, nome, unidade, sentido
  (menor-melhor|maior-melhor)}` no `schema.json` dos dados. Toda medição usa métrica do catálogo e a mesma unidade
  — sem catálogo, cada agente inventaria uma chave e as séries nunca se juntariam.
- **Registro** (`kg medir <nó> --metrica m --valor v --em data --ambiente a --fonte ...`, MCP: `kg_medir`; repetível
  em `kg_registrar` como `medir`): acrescenta ao nó portador a medição do `alvo` (nó medido; padrão: o próprio nó).
  Idempotente pela chave (métrica, alvo, `em`, ambiente, condições): reenviar corrige o valor. Passa pela checagem de
  segredos e valida a fonte (mesma notação das fontes de nós).
- **Consulta** (`kg medicoes <métrica> [--alvo ...] [--ambiente ...] [--tarefa ...] [--desde] [--ate] [--json]`,
  MCP: `kg_medicoes`): séries por alvo de todo o grafo — pontos ordenados com nó portador e fonte, último valor,
  variação absoluta e percentual desde a medição anterior e melhor valor segundo o `sentido`. Medições de nós
  obsoletos ficam de fora, salvo `--incluir-obsoletos`.
- **Gráfico vivo no canvas:** um bloco `visual` de `barras`/`linhas`/`area` pode declarar `medicoes` (a consulta) em
  lugar de `dados` (números digitados). O leitor resolve com o grafo atual — medição nova aparece na próxima leitura,
  sem editar o canvas — mostra a unidade da métrica, a procedência `verificado` com a fonte de cada ponto (detalhe
  "Medições e fontes") e um estado vazio que explica a consulta quando não há pontos. A resolução existe em Python
  (`scripts/kglib/medicoes.py`) e no leitor (`knowledge/viewer/medicoes.js`), com paridade verificada por
  `tests/fixtures/kg_medicoes.json`. Testes: `tests/test_kg_medicoes.py`, `tests/test_kg_canvas_graficos.py`,
  `tests/viewer/test_graficos.mjs`.

## Extração estrutural

`kg extrair [--repo <nome>] [--simular] [--json]` (MCP: `kg_extrair`) lê o código dos repositórios do projeto e mantém no
grafo os **endpoints** (rotas HTTP em Go: `net/http`, chi, gin e echo, com prefixos de `Route`/`Group`), as **tabelas**
(migrations SQL: `CREATE`/`ALTER`/`DROP TABLE`, com o schema do nome ou do `SET search_path`) e os **eventos** (tópicos
Kafka em constantes, produtores e consumidores). Cada item vira um nó com id estável (`endpoint:<repo>-<metodo>-<rota>`,
`tabela:<schema>-<nome>`, `evento:<topico>`), tag `extraido`, domínio do serviço dono e fonte `codigo` com linha e hash, e
o serviço se liga a ele por `expoe`, `persiste-em`, `publica`, `consome` ou `relacionado-a` (quem só declara o tópico).
Um evento publicado por um serviço e consumido por outro liga os dois pelo grafo.

- **Configuração** em `extracao` no `schema.json` dos dados (sem ela, o comando só informa como configurar):
  `{"extratores": ["rotas-go", "migracoes-sql", "topicos-kafka"], "repos": ["enginex-wallet", {"repo": "x",
  "servico": "servico:y", "extratores": [...], "ignorar": [...]}], "ignorar": ["gen/"], "opcoes": {"rotas-go":
  {"ignorarRotas": ["/metrics"]}, "migracoes-sql": {"arquivos": ["**/migrations/*.sql"]}, "topicos-kafka":
  {"constantesDe": ["enginex-commons"], "padraoConstante": "^Topic|Topic$"}}}`. Cada repo precisa de um nó
  `servico:<repo>` (senão vai para `ignorados`). Ignorados por padrão: `*_test.go`, `vendor/`, `mocks/`, `testdata/`,
  diretórios `.x`/`_x` e `*.down.sql`. Erros de configuração vêm com `codigo`, `caminho` e `dica`.
- **Ids:** rotas usam a forma canônica dos parâmetros (`/u/:id` e `/u/{id}` são a mesma rota); rotas diferentes com o
  mesmo slug (`/a-b` × `/a/b`) ganham um sufixo estável de hash. Uma tabela sem schema (nem no nome nem no
  `search_path`) vira `tabela:<nome>`, **global entre repositórios**: duas migrations de serviços diferentes que criam
  `outbox_events` sem schema caem no mesmo nó, com uma aresta `persiste-em` por serviço. Use schema (ou `SET
  search_path`) nas migrations para separá-las.
- **Falsos positivos evitados:** rotas só contam em roteadores conhecidos (variável de `chi.NewRouter`, `gin.New`,
  `echo.New`, `http.NewServeMux`, `Group`/`Route`/`With`, ou parâmetro tipado como roteador), então `client.Get("/x")`
  não vira endpoint; tópicos só contam em arquivos que importam Kafka (kafka-go, sarama, confluent, a biblioteca comum) ou
  num pacote Kafka, com receptor Kafka ou com uma constante de tópico de pacote Kafka como argumento. Em migrations goose, sql-migrate e dbmate, o trecho depois do marcador de "down" é ignorado.
- **Idempotente e não destrutiva:** sem mudança no código, o grafo não muda; uma linha que se moveu é relocalizada; o que
  sumiu fica `obsoleto` ("não encontrado na extração"), com as arestas extraídas; arestas de agentes ligadas a ele ficam
  `suspeito`. **Incerteza nunca obsoleta:** se o extrator teve itens não interpretados no repositório ou uma dependência
  (`constantesDe`) não está no disco, o que sumiu fica `suspeito` com a divergência explicando o motivo
  (`obsolescenciaAdiada` no relatório), e o agente revalida na leitura. Só conta como sumido o que pertence a um
  extrator ativo no repositório. Só nós com a tag `extraido` são reescritos:
  para **adotar** um nó extraído, remova a tag (`kg atualizar-no <id> --remover-tag extraido`) e enriqueça-o; a extração
  passa a só acrescentar fontes e arestas que faltam, como faz com nós escritos por agentes.
- **Relatório** (`--json`): por repositório, `criados`, `atualizados`, `relocalizados`, `obsoletos`,
  `obsolescenciaAdiada`, `suspeitos` (arestas de agentes), `arestas`, `dependenciasAusentes` e `naoInterpretados` (rota
  ou tópico vindo de expressão, com arquivo e linha; não viram nó), além de `ignorados` (repos sem serviço e
  dependências ausentes) e `totais`. `--simular` devolve o relatório sem gravar e é a
  única forma que não exige autor: a extração é uma escrita de agente (`--por` ou `$KG_AGENTE`), com a sessão e a
  proveniência (`origem`/`procedencia`) de qualquer escrita.
- A data da última execução fica em `data/<projeto>/extracao.json` (fora do `graph.json`, que não muda numa reexecução);
  `kg saude` a mostra em `extracao.ultimaExecucao` e `kg doutor` avisa quando passa de 30 dias.

## Domínio dos nós (inferência)

O domínio vem do vocabulário `dominios` do `schema.json` (mudar só o domínio não revalida nem propaga suspeita). Quem grava
não precisa informá-lo: ao **criar** um nó sem `dominio` (e ao **ligar** um nó que ainda não tem), o kg infere um a partir de
quatro sinais, somados com pesos: repositório das fontes (0.45, via `dominios[].repos` do schema), domínio dos vizinhos
(0.3, ponderado pela proximidade; vizinho de domínio inferido vale metade), domínio dos outros nós da mesma `tarefa`
(0.3) e semelhança do título/resumo com a `descricao` de cada domínio (0.1). Só aplica com confiança >= 0.6 e vantagem
>= 0.2 sobre o segundo; grava `dominio` e `dominioOrigem: "inferido"` e a resposta traz `dominioInferido`
(`{dominio, confianca, motivo}`; no `ligar`, também o `no`). Sinais empatados deixam o nó sem domínio e a resposta traz
`dominioSugerido` (até dois candidatos).

- **Conflito repositório x tarefa**: se apontam para domínios diferentes, a tarefa só prevalece com maioria clara (>= 3
  nós ponderados e >= 70% deles num domínio); então o repositório sai da conta e o motivo diz "repositório X diverge".
  Sem vitória clara o nó fica sem domínio e os dois domínios vão como candidatos (`dominioSugerido`, `semClassificacao`):
  o agente decide. Ser dono do código não diz sobre que assunto o nó é; a tarefa em curso diz.
- **`dominioOrigem`**: `declarado` (informado por `--dominio`/`dominio`; sempre prevalece), `inferido` ou `nenhum`.
  `atualizar-no` com o mesmo domínio que o nó já tem não muda nada (um `inferido` continua `inferido` e a proveniência não
  é reescrita); só um domínio diferente, ou um nó sem domínio, grava `declarado`. O extraído herda do serviço dono o
  domínio e o `dominioOrigem`, então o desconto "inferido vale metade" vale também para eles.
  `--sem-dominio` (MCP: `sem_dominio`), em `adicionar-no` e `atualizar-no`, é a escolha explícita de não ter domínio
  (`nenhum`): a inferência nunca classifica esse nó, nem depois de ganhar arestas. Nós extraídos (tag `extraido`) seguem o
  domínio do serviço dono, e nós que já têm domínio nunca são reclassificados.
- **Mapa de repositórios**: `"dominios": [{"id": "carteira", ..., "repos": ["enginex-wallet", "enginex-payment"]}]`; um
  repositório só pode estar em um domínio (`kg validar` falha e indica o repetido) e `kg validar` avisa os repositórios
  citados nas fontes que nenhum domínio mapeia. Mapeie só repositórios cujo conteúdo cabe quase sempre num domínio; os que
  espalham nós por vários domínios vão em `reposSemDominio` (lista no topo do schema, fora de `dominios[].repos`), que o
  aviso pula (no enginex: `enginex-admin`, `enginex-frontend-admin` e `enginex-admin-ie582-bench`).
- **Leitura**: `kg mostrar` (MCP: `kg_mostrar`) de um nó sem domínio traz `dominioSugerido` (até dois candidatos, com
  confiança e motivo), calculado na hora e sem gravar nada.
- **Lote**: `kg manutencao --inferir-dominios [--json]` (MCP: `kg_manutencao` com `inferir_dominios: true`) aplica a
  inferência a todos os nós sem domínio e devolve `classificados` (`{id, dominio,
  confianca, motivo}`) e `semClassificacao` (`{id, candidatos}`). Só os classificados mudam no `graph.json` (o ciclo não é
  tocado; o bloco `origem` registra quem classificou, `kg-manutencao` se não houver autor). Todos os nós são avaliados
  contra o estado do início da passada, então a ordem dos nós não importa, e os nós classificados pela própria execução
  nunca contam como vizinhos nem como nós da tarefa dos demais (sem bola de neve). Sem a opção, `kg manutencao`
  faz a manutenção de sempre (e `kg_manutencao` sem argumentos devolve o mesmo JSON).
- **Calibração**: `python3 tests/apoio/validar_dominios.py [projeto] [--cenario completo|criacao|repo] [--erros]` esconde o
  domínio de cada nó classificado, roda a inferência e mede o acerto entre os aplicados em três cenários: completo, criação
  (sem o sinal de vizinhos, o que o nó recém-criado tem) e só repositório (meta >= 85% nos dois primeiros).

## Registro em lote (transacional)

Ao terminar uma tarefa, grave tudo de uma vez: `kg registrar --de-json lote.json` (MCP: `kg_registrar`) aplica numa
**única transação** até 100 operações — `criar_no`, `atualizar_no`, `ligar` e `revalidar` — na ordem dada. O lote é
validado inteiro sobre uma cópia do grafo: se qualquer operação falhar, **nada é gravado** e a resposta lista todos os
erros de uma vez, cada um com o caminho (`operacoes[2].fontes[0]`), código e dica, para corrigir e reenviar.

- **Referências locais:** `criar_no` pode declarar `"ref": "$limite"` e as operações seguintes usam a ref no lugar do id
  (`origem`, `destino`, `id`) — o nó e a aresta que o liga são gravados juntos. Ref inválida, repetida ou usada antes de
  declarar falha com `LOTE_REFERENCIA_INVALIDA`; ref cuja criação falhou gera erro marcado `consequencia`.
- **Sem ilhas por construção:** nó criado no lote que termina sem aresta nenhuma falha o lote com `NO_ILHADO`, a menos
  que a criação declare `ilhado_permitido` com um motivo (registrado na nota de histórico do nó).
- `tarefa`, `por` e `nota` no lote valem para todas as operações que não os declaram. `--simular` (MCP: `simular`)
  valida e devolve a resposta (`criados`, `refs`, `alterados`, `revalidados`, `avisos`) sem gravar.
- `segredo_confirmado` vale só na operação que o declarar; a confirmação do lote inteiro não é aceita.

## Leitura econômica (respostas enxutas)

Contexto é o recurso mais caro de um agente; as leituras do kg economizam sem quebrar ninguém. Sem parâmetros, as
respostas continuam como sempre foram (leituras de item passam a trazer `etag`, aditivo).

- **Projeção:** `kg_mostrar`, `kg_vizinhos`, `kg_buscar`, `canvas_obter` e `canvas_listar` aceitam `campos` (nomes de
  campos de topo, ex.: `["titulo","resumo","fontes"]`) e devolvem só eles, mais o `id`; campos inexistentes voltam em
  `camposIgnorados` (CLI: `--campos`, com `--json`).
- **Compacto:** `formato: "compacto"` (CLI: `--formato`) omite `ciclo.historico`, `impressoes` e o `historico` de
  canvases, e resume `ciclo` em `status` efetivo, `nivel` e `validadoEm`.
- **Por seção:** `canvas_obter` aceita `secao` (um id ou vários; CLI: `--secao`, repetível) e devolve só as seções
  pedidas, na ordem do documento, com título, revisão e fontes do canvas; seção inexistente erra com a lista das
  seções existentes.
- **Condicional:** todo item lido traz `etag` (hash do conteúdo gravado). Com `se_diferente_de: <etag>` (CLI:
  `--se-diferente-de`), se nada mudou a resposta é só `{inalterado: true, etag}` (canvas acrescenta `revisao`) —
  conferir antes de atualizar não custa o documento inteiro.
- **Paginação:** `kg_buscar`, `kg_pendentes`, `canvas_listar` e `kg_vizinhos` aceitam `cursor` e devolvem
  `proximoCursor` quando há mais resultados que o `limite` (CLI: `--cursor`/`--limite`). O cursor é opaco; se o grafo
  mudou desde a primeira página, a resposta segue pela posição e marca `grafoAlterado: true`.
- **Truncamento:** `max_caracteres` (CLI: `--max-caracteres`) corta `detalhes` e textos de blocos acima do limite,
  marcando cada corte com `truncado: true` e o tamanho original.

## Specs e Changes

Além dos fatos observados (grafo), o kg guarda **o que o produto deve fazer**: especificações vigentes e **Changes**
(propostas com requisitos, cenários, deltas, decisões e tarefas), por projeto, em TOON. O contrato completo, o ciclo
de vida e as regras estão em [`skills/kg/changes.md`](skills/kg/changes.md).

```bash
kg spec listar | mostrar <capacidade> [--requisito r] [--toon]
kg change criar --de change.toon --classificacoes niveis.json   # canvas gerado junto
kg change listar | mostrar <id> [--secao s] [--item delta:d1] | validar <id> | simular <id> | diff <id>
kg change propor|aprovar|iniciar|verificar|arquivar <id> --revisao N
kg change impacto|conflitos|conformidade <id> ; kg change drift [--registrar]
kg change evidencia <id> --revisao N --cenario cap#req#cen --ambiente local --fonte codigo:... --executar -- <teste>
```

- **Estados:** `rascunho → proposta → aprovada → em-implementacao → verificada → arquivada` (ou `cancelada`). Mudar o
  contrato cria revisão e invalida aprovação e verificação; progresso e evidências não.
- **Aprovação humana:** obtida na conversa e registrada com nome e resposta da pessoa (`--aprovado-por`,
  `--confirmacao`); nomes de agentes são recusados. É um registro auditável, não uma autenticação: o kg confia que o
  agente copiou a resposta real.
- **Transação:** consolidar toca vários arquivos; o kg prepara o conjunto, publica um marcador de commit e conclui a
  troca (a próxima leitura recupera uma interrupção). Fica a versão antiga ou a nova, nunca a mistura.
- **Conflitos:** mesmo requisito, identidade repetida, dependência removida e baseline divergente bloqueiam; mesmo
  arquivo, nó ou texto parecido só avisam.
- **Conformidade:** cada cenário fica `aprovado`, `falhou`, `nao-verificado` ou `desatualizado` (revisão ou fonte
  mudou). Prova cuja fonte mudou deixa de contar quando há prova válida da mesma revisão registrada depois dela (ela
  aparece com `superada: true`); sem prova mais nova, precisa ser refeita. Exceção manual exige justificativa e pessoa, e continua contando como sem prova. Pelo MCP só se registra o
  resultado; rodar o teste pelo kg é só pela CLI (passa pelas permissões de comando do harness).

### TOON e Canvas

Cada Change tem `change.toon` (contrato das máquinas) e `canvas.json` (leitura humana, vinculado a revisão e hash; os
blocos `norma` citam itens por id e são preenchidos do contrato). O codec (`scripts/kglib/toon.py`) é um **subconjunto
estrito do TOON 4.4**, sem dependências, conferido contra `@toon-format/toon` 4.4.0; não implementa cabeçalhos
tabulares aninhados nem delimitadores alternativos. Alternativas avaliadas: a biblioteca de referência (Node, o que
traria um segundo runtime) e portes Python de terceiros (dependência externa numa ferramenta sem dependências).
**Economia de tokens:** nos dados reais deste repositório (`python3 tests/apoio/medir_toon.py`), TOON ficou 2–3%
**maior** que JSON compacto e 12–18% menor que JSON indentado (conteúdo majoritariamente prosa; tokens estimados como
caracteres/4). Não prometa economia.

No visualizador, `changes.html` lista as Changes e specs e mostra antes/depois, cenários, decisões, impacto, tarefas,
evidências, histórico e diff por revisão (só leitura).

## Modelos por harness (`kg:config`)

`kg config abrir` (ou `/kg:config`) abre um painel **local** para os cinco papéis — `simples`, `medio`, `alto`,
`complexo` e `orquestrador` — de cada harness, independentes entre si, com override opcional por projeto. A
configuração fica em `~/.config/kg/harness.json` (`KG_CONFIG_DIR` troca), nunca no repositório e sem credenciais. O
painel é um servidor separado, só em loopback, com token de sessão e conferência de `Host`/`Origin`; o visualizador
continua somente leitura.

```bash
kg config capacidades            # o que cada harness instalado aceita
kg config definir --harness codex --papel medio --provedor openai --modelo <id> --esforco high
kg config preview|aplicar|reverter --harness codex [--escopo usuario|projeto]
kg config politica --escalonar sim --max-tentativas 2 --max-promocoes 1 --paralelismo 2
kg config doutor
```

| Harness (conferido em) | Agentes gerados | Comandos | Catálogo de modelos | Limitações |
|---|---|---|---|---|
| Claude Code 2.1.332 | `agents/kg-<papel>.md` (`model`, `effort`) | `/kg:<nome>` | não há: apelidos ou id `claude-*` | provedor sempre Anthropic; esforço por modelo não verificável antes de rodar |
| Codex CLI 0.171.0 | `agents/kg-<papel>.toml` (`model`, `model_reasoning_effort`, `model_provider`) | skill `$kg:<nome>` | `models_cache.json` | sem comandos `/`; a skill não troca o modelo da sessão principal |
| OpenCode 2.4.2 | `agents/kg-<papel>.md` (`model: provedor/modelo#variante`) | `/kg:<nome>` | `opencode api GET /api/model` | o subagente não aplica a variante do agente (o kg manda passá-la em `model`); `opencode run` não executa comandos `/` |

Aplicar mostra o diff, faz backup, preserva arquivos de terceiros (de mesmo nome só com `--forcar`), é idempotente e
restaura tudo se falhar (`kg config recuperar` depois de uma interrupção). Reinicie o harness depois; no Codex, hooks
novos pedem aprovação em `/hooks`. `kg instalar` instala os comandos `kg:*`; os agentes só com `kg config aplicar`.

**Presets ilustrativos** (exemplos do usuário; não são padrões nem garantem que o id exista na sua conta — escolha os
ids reais no painel):

| Papel | Exemplo OpenAI | Exemplo Anthropic |
|---|---|---|
| simples | Luna, medium | Haiku, high |
| medio | Luna, xhigh | Sonnet, medium |
| alto | Terra, high | Sonnet, high |
| complexo | Sol, high | Opus, high |
| orquestrador | Luna, high | Sonnet, medium |

No OpenCode, combine provedores que estejam realmente habilitados.

## Orquestração por nível

`kg:apply` faz o agente da sessão orquestrar: `kg orquestrar plano <id> --harness h` diz o que está pronto (DAG,
aprovação, escopo sem colisão, paralelismo, agente instalado igual ao perfil), `despachar` abre um lease, o harness
delega pelo mecanismo nativo e `resultado` registra tentativa, evidências e a **configuração efetiva** que o harness
informou (ou "não confirmada"). Modelo diferente do pedido não é aceito sem o usuário. Interrompeu: `retomar` e
`reconciliar` pelo estado real antes de repetir. Escalonamento é desligado por padrão. O kg não executa modelos.

## Migração do OpenSpec e cutover

```bash
kg migrar openspec                      # simulação: contagens, mapeamentos, conflitos, erros e lacunas
kg migrar openspec --aplicar            # transacional, com backup; reimportar não duplica
kg migrar openspec --aplicar --resolver "<chave>=manter|origem"   # conflito com dado nativo
kg migrar conferir                      # contagem independente da origem × kg
kg migrar reverter <idImportacao>
kg migrar cutover                       # gates da fase 0
```

Os originais são copiados byte a byte para `data/<projeto>/importacao/origem/`; o que não coube no modelo vira lacuna
com arquivo e linha. Histórico importado **não** é verificação nem aprovação.

O **cutover** (o kg passar a ser a autoridade) só é possível com: as seis Changes da fase 0 verificadas por evidência
no kg; os cinco fluxos e os itens de aceitação registrados como `ok` em cada um dos três harnesses
(`kg migrar registrar-e2e`); perfis completos nos três; a migração conferida contra a origem atual; e então a
**aprovação humana** (`kg migrar cutover --aprovar --aprovado-por <pessoa> --confirmacao "..."`). Nada é apagado: o
OpenSpec continua no git, e `kg migrar cutover-reverter --motivo "..."` devolve a autoridade. Desativar os comandos
`openspec`/`opsx` é uma decisão sua, depois disso.

## Autoria e sessão

Toda escrita diz quem a fez e em qual sessão. O autor vem de `--por` (MCP: `por`) ou de `$KG_AGENTE`; sem nenhum dos
dois a escrita é recusada com `AUTORIA_AUSENTE` e nada muda (`kg instalar` já define `KG_AGENTE` por host). Scripts e
testes que escrevem pela CLI precisam definir `KG_AGENTE`. A sessão vem de `$KG_SESSAO`; sem ela, o servidor MCP gera um
id (`s-` + 8 hex) ao iniciar e o usa em todas as escritas do processo, e a CLI gera um por chamada.

- Nós têm `origem: {criadoPor, sessao}`, e cada mudança de conteúdo, classificação ou revalidação grava
  `atualizadoPor`, `atualizadoEm` e `sessaoAtualizacao`. Nas arestas o mesmo bloco se chama `procedencia`, porque
  `origem` já é o nó de saída. Cada entrada de `ciclo.historico` e do `historico` dos canvases tem `por` e `sessao`.
- `kg manutencao` completa os itens antigos com `criadoPor: "desconhecido"`, sem sessão e sem inventar autoria;
  `kg validar` só avisa sobre itens sem o bloco.
- `buscar` e `pendentes` aceitam `--por <agente>` (itens que o agente criou, atualizou ou revalidou); `kg saude` traz
  `porAgente` (criados e revalidados) e `semAutoria`.
- `kg sessao <id> --json` (MCP: `kg_sessao`; sem `id`, a sessão do próprio servidor) lista o que a sessão criou,
  atualizou ou revalidou (nós, arestas e canvases), com a operação e o instante, para auditar ou corrigir.
- **Código não commitado:** uma fonte `codigo` cujo arquivo tem mudanças não commitadas ou não está rastreado
  (inclusive num repositório ainda sem commits) é gravada com `naoCommitado: true`, e a resposta traz `avisos` (o fato
  pode não chegar ao repositório). Arquivo ignorado pelo git não é marcado: a resposta só avisa que a fonte é ignorada. Quando o arquivo é commitado com o mesmo conteúdo, `kg verificar-fontes` (e `kg canvas verificar`) tira a
  marcação, atualiza o `commit` e lista a fonte em `commitadas`.

## Diário de mudanças

Toda escrita acrescenta ao diário do projeto um evento por item afetado, em `data/<projeto>/diario/<AAAA-MM>.jsonl`
(uma linha JSON por evento, só com acréscimos, versionado). O diário responde "o que mudou desde ontem?" mesmo para
escritas ainda não commitadas, e traz o autor e a sessão de cada uma.

```json
{"em":"2026-11-20T14:02:11Z","operacao":"criar","id":"conceito:pool-de-dominios","natureza":"no","por":"claude","sessao":"s-7f3a91bc","tarefa":"ie-600"}
```

- `operacao`: `criar`, `atualizar`, `ligar`, `revalidar` (com `resultado`), `obsoletar`, `remover` ou `manutencao`;
  `natureza`: `no`, `aresta` ou `canvas`; `campos` lista só os **nomes** dos campos alterados, nunca valores (o diário não
  duplica conteúdo nem guarda segredo). Itens que a escrita tocou como consequência (arestas obsoletadas por uma
  revalidação `invalido`, suspeitas da manutenção) saem como `obsoletar` ou `manutencao`.
- Lotes geram um evento por item: a extração estrutural e `kg manutencao` / `kg verificar-fontes` / `kg canvas verificar`
  (autor opcional nessas escritas mecânicas) registram cada nó, aresta ou canvas tocado.
- O evento é gravado na mesma trava e antes da troca atômica do `graph.json` (ou do canvas): escrita recusada não deixa
  evento e, se a troca falhar, o evento é desfeito. `kg validar` não depende do diário.
- `kg mudancas [--desde 24h|7d|2w|<data>] [--ate <data>] [--dominio] [--tarefa] [--por] [--natureza] [--operacao] --json`
  (MCP: `kg_mudancas`; padrão: 7 dias) devolve `{periodo, eventos, resumo}`: os eventos em ordem cronológica e o resumo
  com contagens por operação, tipo de nó e domínio e os itens distintos tocados (`removido: true` quando já não existem).
  `--ate` com uma data sem hora vale até o fim do dia. O domínio de uma aresta ou de um canvas é o dos nós que ele liga.
- O servidor expõe a mesma consulta, só leitura, em `GET /diario.json?desde=&ate=` (e `/<projeto>/diario.json`).
- **Visualizador:** o botão **Mudanças** no cabeçalho liga o modo e escolhe o período (24 horas, 7 dias, 30 dias ou
  desde uma data). Os nós tocados ganham um contorno por operação, além da cor (anel contínuo = criado, tracejado =
  alterado, pontilhado = revalidado) e o resto é atenuado; o painel lista os eventos por dia, e clicar num evento foca o
  item (ou abre o canvas). Uma relação marca as duas pontas como alteradas. O período fica na URL (`#mud=7d`,
  `#mud=2026-11-01`). Sem eventos, o painel avisa e o grafo fica normal.

## Uso e utilidade

O kg agrega localmente, por dia e por id, itens devolvidos em busca/contexto/vizinhança e itens lidos ou usados depois
na mesma sessão. Termos ausentes são guardados individualmente, nunca a consulta inteira. Os dados ficam em
`data/<projeto>/.uso/uso.json`, fora do versionamento, com poda após 180 dias; `KG_TELEMETRIA=0` desliga a gravação.
Não há envio remoto. A CLI acompanha leituras seguidas de uso entre processos quando `KG_SESSAO` está definido; o MCP
mantém a sessão no processo. Falhas nessa gravação não bloqueiam buscas ou escritas.

Marque um item sem alterar o grafo com `kg util <id> util|inutil|enganoso --motivo "..."` (MCP: `kg_util`). As avaliações
guardam autor, sessão e motivo de até 280 caracteres. `enganoso` orienta conferir a fonte e revalidar (`kg_revalidar`);
quem corrige é o agente, não a avaliação.

`kg pendentes` desempata itens de mesma prioridade pelos usos nos últimos 30 dias. `kg saude` e `kg_saude` incluem
`maisUsados`, `nuncaConsultados` (sem leitura em 90 dias), `candidatosObsolescencia` e `lacunasFrequentes`. O bônus
logarítmico de uso na busca dos agentes é opcional: configure `busca.reforcoUso` entre 0 e 1 no `schema.json` do projeto;
ausente ou zero mantém o ranking atual. O visualizador não aplica esse reforço.

## Segredos

Conteúdo não secreto é gravado normalmente. O que parece segredo (senha, token, OTP, chave privada…) é recusado por
padrão, sem ecoar o valor. O agente deve perguntar ao cliente (sim/não, por segredo e destino, avisando que o valor pode
ficar em histórico, diffs e backups) e só com um sim claro repetir a escrita com `--segredo-confirmado` (MCP:
`segredo_confirmado`), válido só para aquela chamada. `kg validar` apenas avisa sobre segredos já guardados.

## Diferenças entre revisões e comparação de canvases

Cada gravação guarda o **conteúdo da revisão anterior** em `canvas/.revisoes/<id>/<n>.json` (as 10 mais recentes;
remover o canvas remove os instantâneos). O diff compara duas revisões por seção e por bloco (pelos `id`): adicionados,
removidos, movidos e alterados, com os campos que mudaram e, nos textos, as palavras inseridas e removidas.

- `kg canvas diff <id> [--de N] [--para M]` (MCP: `canvas_diff`; rota `/<projeto>/canvas/<id>/diff.json?de=&para=`),
  sem parâmetros compara a atual com a anterior. Rotas de leitura: `/<projeto>/canvas/<id>/revisoes.json` e
  `/<projeto>/canvas/<id>/revisao/<n>.json`.
- **Conflito com informação:** `CANVAS_REVISAO_CONFLITANTE` (em `canvas_atualizar` e `canvas_remover`) traz o
  `resumo` do diff entre a revisão que o agente tinha e a atual, e os `autores` intermediários — use `canvas_diff`
  para reaplicar a sua mudança sem apagar a de ninguém.
- **No leitor:** o histórico de cada canvas oferece escolher duas revisões e ver as diferenças com marcas rotuladas
  (inserido/removido/alterado, com ARIA, nunca só cor). A comparação de dois canvases lado a lado (`#comparar=<a>,<b>`
  ou a ação "Comparar com…" no leitor) alinha as seções pelo `id` ou título, marca "só neste canvas", rola as colunas
  juntas e, em telas estreitas, alterna por abas.
- Testes: `tests/test_kg_canvas_diff.py`, `tests/test_kg_canvas.py`, `tests/test_kg_servidor.py`,
  `tests/viewer/test_canvas_comparar.mjs`.

## Canvases: explicações visuais ligadas ao grafo

Além de nós e arestas, o kg guarda **canvases**: explicações escritas por agentes numa DSL JSON semântica
(nunca HTML/CSS/JS), em `data/<projeto>/canvas/<id>.json`. Cada canvas cita os nós que explica (`nos`) e suas fontes
(mesma notação e mesmo hash das fontes dos nós). `kg canvas verificar` marca como desatualizado o canvas cuja fonte ou nó
mudou. O contrato da DSL está em [`skills/kg/canvas.md`](skills/kg/canvas.md).

```bash
kg canvas criar --de-json doc.json --no servico:enginex-wallet   # erros vêm com codigo/caminho/dica (--json)
kg canvas atualizar <id> --revisao N --de-json patch.json         # revisão otimista: conflito é recusado
kg canvas listar --no <nó> | buscar <termos> | textos | mostrar <id> | validar --de-json doc.json | verificar
kg canvas deep <indice>                                           # andamento de uma coleção N1/N2/N3
kg canvas exportar <id> --formato md [--secao <id>]               # Markdown sem HTML, pronto para PR ou ticket
```

**Exportar para fora do kg:** `kg canvas exportar` (MCP: `canvas_exportar`; rota só leitura `/canvas/<id>.md?secao=`)
converte o canvas, ou uma seção, em Markdown: textos, tabelas e código seguem como estão; diagramas, padrões visuais e
recortes do grafo viram listas de entidades e relações com a procedência, gráficos viram tabela com a unidade, e o fim traz
fontes e nós citados com links para o visualizador (`--base-url` ajusta o endereço). No leitor, o menu "Exportar" escolhe o
escopo (documento ou seção atual) e o formato (HTML, SVG, PNG em escala 2× ou Markdown, idêntico ao da CLI), e "Imprimir / PDF"
imprime o documento em tema claro, uma seção por página. Diagramas, padrões visuais, gráficos e recortes do grafo têm
"Exportar imagem" (PNG ou SVG) no próprio bloco.

Blocos: texto, avisos, tabelas, código, métricas, cartões, etapas, comparações, abas, árvores, grades, o **recorte vivo do
grafo** (`grafo`), **diagramas** com layout automático e **narrativa animada** (`roteiro`), e 12 **padrões visuais**
(anatomia, matriz, máquina de estados, vista explodida, sequência, causa e efeito, espectro, antes e depois, árvore de
decisão, fluxo de dados, código anotado e linha do tempo) e seis **gráficos estatísticos** (barras, linhas, área,
pizza, dispersão e histograma), com procedência `verificado|inferido|hipotetico`. O inspector do grafo mostra gráficos
das relações e da vizinhança do nó selecionado, e das revisões quando há histórico.
Coleções **deep** organizam um índice e páginas em três níveis, com alegações qualificadas e revisão que expira.

Grafo e canvases são um único espaço em `http://127.0.0.1:8765/`: sem `KG_PROJETO`, a raiz lista os projetos e a
página global de tarefas continua disponível em `/tarefa.html`; abrir um canvas (pela seção "Canvases" da barra
lateral, pela paleta `Ctrl+K`, pelo topo do inspector ou por `#c=<id>` na URL) o encaixa ao lado do grafo, que destaca os
nós citados; clicar num nó dentro do canvas foca o grafo sem sair dele. Nós explicados por canvas têm um selo de
documento. O leitor é uma leitura única: o documento contínuo com um índice de seções (atual, lidas e "continuar de onde parou") e um botão Foco para ler uma seção por vez; seção e Foco ficam na URL (`#c=<id>&secao=<id>&foco=1`). Grafo e leitor compartilham oito temas (grafite e papel, mais forja, ultravioleta, ácido, pergaminho, algodão-doce e maresia), escolhidos no botão de paleta do cabeçalho; o leitor tem ainda destaques semânticos e atualização ao
vivo. `canvas.html?avulso=1#c=<id>` abre um canvas isolado (impressão, compartilhamento); `canvas.html` sem isso
redireciona para o espaço.

**Trilhas de leitura:** um canvas pode declarar `trilha` com público, domínio e 2–30 passos para canvases/seções ou nós. O visualizador as lista no painel e em `/projetos/`; seu condutor abre cada passo, guarda o progresso local e sinaliza referências desatualizadas. Mantenha uma trilha por domínio. Veja o contrato e o exemplo em [`skills/kg/canvas.md`](skills/kg/canvas.md#trilhas-de-leitura).

## Agentes (MCP)

`kg mcp` é um servidor MCP por stdio com as ferramentas `kg_*` (grafo) e `canvas_*` (canvases), que usam as mesmas
funções da CLI. `kg instalar [--alvos claude,codex,cursor,opencode] [--projeto <dir>] [--simular]` registra o servidor e
a skill [`skills/kg`](skills/kg/SKILL.md) em cada agente, com backup e sem duplicar; `kg desinstalar` remove só o que
instalou e `kg doutor` diagnostica. No Claude Code, `--projeto <dir>` grava em `<dir>/.mcp.json` em vez de `~/.claude.json`.

### O ambiente garante o ciclo (hooks e plugin)

Consultar antes, registrar ao final deixa de depender da memória do agente: no Claude Code, no Codex e no opencode,
`kg instalar` também registra a integração de sessão, com o mesmo núcleo (`kg hook <evento> --host <alvo>`):

- **Briefing no início** (e após compactar, no máximo 15 linhas): projeto ativo, até 3 tarefas com atividade nos
  últimos 7 dias, os itens vencidos/suspeitos com fonte no repositório do diretório atual e o lembrete do fluxo. No
  Claude Code e no Codex vem do hook `SessionStart`; no opencode, o plugin acrescenta ao prompt de sistema (sem o
  gancho, cai para uma mensagem `noReply` na criação da sessão) e recalcula após `session.compacted` — a compactação
  também pede que o resumo preserve os ids do kg.
- **Registro de edição**: hook pós-ferramenta (`Edit|Write|MultiEdit|NotebookEdit` no Claude Code, `apply_patch` no
  Codex, ferramentas de edição no opencode) marca que a sessão alterou arquivos; sai em milissegundos e nunca muda o
  resultado da ferramenta.
- **Cobrança na parada**: se a sessão alterou arquivos e, desde o início, não gravou nada no kg nem declarou o
  contrário, o agente recebe **uma única vez** a instrução de registrar (com fonte e ligado a nós existentes) ou
  chamar `kg_nada_a_registrar` com o motivo (até 280 caracteres, host e sessão vêm no próprio texto da cobrança; CLI:
  `kg nada-a-registrar --motivo ...`). No Claude Code e no Codex isso bloqueia a parada (`decision: block`); no
  opencode vira uma mensagem quando a sessão fica ociosa. Subagentes e sessões filhas não são cobrados, o turno
  continuado não cobra de novo e falhas são silenciosas (nada de kg não trava a sessão; `KG_DEBUG=1` ecoa no stderr).
- **Instalação por host**: Claude Code em `~/.claude/settings.json` (ou `<projeto>/.claude/settings.json`), Codex em
  `$CODEX_HOME/hooks.json` (ou `<projeto>/.codex/hooks.json`), mesclado sem tocar nas entradas de terceiros, e
  opencode em `~/.config/opencode/plugins/kg.js` (ou `<projeto>/.opencode/plugins/kg.js`). No Codex, hooks novos ou
  alterados precisam ser aprovados uma vez em `/hooks`. `kg desinstalar` remove só o que é do kg; `kg doutor` mostra
  por host se está instalado e respondendo, o lembrete de aprovação do Codex e os ganchos que a versão do
  `@opencode-ai/plugin` oferece. O Cursor continua só com a skill.
- **Desligar tudo**: `KG_HOOKS=0` — hooks e plugin ficam neutros, e o `kg doutor` informa que estão desligados. As
  declarações de "nada a registrar" ficam em `data/<projeto>/sessoes.jsonl` e aparecem por agente em `kg saude`
  (`nadaARegistrar`).

### Resources (anexar conteúdo à conversa)

O servidor também publica o conteúdo do kg como resources: `kg://<projeto>/no/<id>` e `kg://<projeto>/aresta/<id>` em
Markdown legível (título, tipo, resumo, detalhes, status efetivo, fontes e relações com descrição);
`kg://<projeto>/canvas/<id>` e `kg://<projeto>/canvas/<id>/secao/<secao>` em JSON (a DSL com a revisão); e
`kg://<projeto>/saude` com o relatório de saúde do grafo. `resources/list` pagina canvases e nós não obsoletos com
`nextCursor`; URI desconhecida ou de outro projeto devolve erro listando os formatos aceitos.

Com `resources/subscribe` (limite de 100 por sessão), o servidor observa o disco a cada 2 s enquanto houver assinaturas
e notifica `notifications/resources/updated` quando o conteúdo assinado muda — escritas de qualquer processo contam,
não só as do próprio servidor — e `notifications/resources/list_changed` quando nós ou canvases são criados ou
removidos.

### Prompts (fluxos prontos)

O host oferece os fluxos do kg como comandos: `/kg-comecar <descricao>`, `/kg-registrar <tarefa>`,
`/kg-explicar <assunto>` e `/kg-revisar-canvas <id>`. Cada um devolve a instrução do fluxo (lida de
`skills/kg/prompts/`, a mesma fonte da skill) com os dados do kg incorporados como resources: `kg-comecar` os
primeiros resultados da busca pela descrição, com os vencidos e suspeitos destacados para confirmar na fonte;
`kg-registrar` o que a tarefa já gravou; `kg-explicar` os nós citados e os canvases existentes sobre eles;
`kg-revisar-canvas` o canvas a revisar com sua desatualização. Argumento obrigatório ausente é erro JSON-RPC.

Testes do visualizador e do leitor: `cd tests/viewer && npm install && npm test`.
