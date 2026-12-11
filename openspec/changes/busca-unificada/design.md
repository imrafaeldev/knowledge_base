## Context

A busca existe hoje em três lugares, com regras parecidas mas independentes:
- `scripts/kglib/busca.py` faz `buscar` só em nós;
- `knowledge/viewer/busca.js` espelha essa busca, e a paridade é verificada por `tests/fixtures/kg_busca.json` em `test_kg_busca.py` e `tests/viewer/test_viewer.mjs`;
- `scripts/kglib/canvas.py` faz `buscar` só em canvases, sobre `canvas_dsl.textos(doc)`.

As três usam substring, exigem todos os termos e somam pesos fixos por campo. O visualizador conhece dos canvases apenas o resumo (`canvas/indice.json`), não o texto. O projeto não usa dependências externas, é servido por `kg servir` ou pelo build estático (`viewer/build.sh`, Cloudflare) e precisa funcionar offline. Escala atual: 205 nós e 45 canvases (cerca de 160 KB de texto) no enginex. Ver `proposal.md` para a motivação.

## Goals / Non-Goals

**Goals:**
- Um único algoritmo, escrito duas vezes (Python e JS), com a paridade garantida pela fixture.
- Índice em memória, montado a cada chamada na CLI e no MCP, e uma vez por carga no visualizador.
- Pesos e constantes concentrados num lugar só e ajustados com consultas reais do enginex.

**Non-Goals:**
- Busca semântica por embeddings. Os sinônimos e os apelidos cobrem PT↔EN; embeddings podem vir numa change futura.
- Índice persistido em disco, servidor de busca ou SQLite FTS. Não se justificam nessa escala e quebrariam a paridade com o JS.
- Buscar dentro do código-fonte dos repositórios (as `fontes`).
- Sinônimos com mais de uma palavra.

## Decisions

### D1. Motor com duas etapas: `pontuar` e `selecionar`

O motor tem quatro funções públicas, com o mesmo nome nos dois lados:

- `corpus(grafo, canvases, sinonimos)` monta os documentos, o vocabulário (termo → frequência por campo de cada documento), os tamanhos médios por campo e os graus.
- `pontuar(corpus, consulta, incluir_obsoletos)` devolve todos os candidatos que casam com pelo menos um termo, cada um com `cobertura` (quantos termos casaram), `pontuacao` e trechos. Os candidatos ainda não passam pelos filtros.
- `selecionar(candidatos, filtros, limite)` aplica os filtros e depois a regra "todos os termos primeiro, parciais quando faltar" sobre os que passaram, e monta o envelope `{resultados, termosAusentes, parcial, total}`.
- `buscar_tudo` encadeia as três funções.

Separar as etapas tem dois motivos. Primeiro, deixa a página de busca calcular as facetas reaplicando só `selecionar` a cada combinação, sem pontuar de novo. Segundo, garante que os filtros não mexem na pontuação (spec "Filtros").

`busca.buscar` (só nós, lista) continua como atalho interno para quem já o chama, montado sobre `buscar_tudo` com `natureza=no`.

Alternativa rejeitada: filtrar antes de pontuar, como hoje. A pontuação passaria a depender dos filtros, porque a raridade do termo seria calculada só sobre o que passou, e as facetas exigiriam pontuar N vezes.

### D2. Documentos e campos

Pesos de campo `P`:

| Natureza | Campo | P |
|---|---|---|
| nó | `titulo` | 5 |
| nó | `apelidos` | 5 |
| nó | `tags` | 4 |
| nó | `id` | 3 |
| nó | `resumo` | 2 |
| nó | `detalhes` | 1 |
| nó | `arestas` | 1 |
| canvas | `titulo` | 5 |
| canvas | `tags` | 4 |
| canvas | `descricao` | 2 |
| canvas | `conteudo` | 1 |
| seção | `titulo` | 3 |
| seção | `conteudo` | 1 |

O texto pesquisável de um canvas sai de `busca.textos_canvas(doc)` (Python): `{id, titulo, descricao, tags, estado, nos, texto, secoes: [{id, titulo, texto}]}`.
- O texto de cada seção é `canvas_dsl.textos(secao)` juntado.
- O `texto` geral é o texto do documento fora de `secoes`, `titulo`, `descricao` e `tags`.
- O `conteudo` do canvas é o `texto` geral mais o texto de todas as seções.

Esse formato é exatamente o que o servidor e o build publicam em `canvas/textos.json` (`kg canvas textos --json`). O JS não reimplementa a extração, então a paridade vem de construção.

As seções não entram no ranking principal. Depois que um canvas é selecionado, as seções dele são pontuadas com a mesma fórmula e o mesmo IDF do corpus. Entram em `secoes` as até 3 com maior cobertura, depois maior pontuação, depois na ordem do documento.

### D3. Termos e radical

O primeiro passo é `normalizar`: NFKD, remover as marcas combinantes e passar para minúsculas. Em seguida, os termos são as sequências `[a-z0-9]+`.

`radical(t)` só se aplica quando `len(t) >= 4`. A primeira regra que casar vale, e as regras de sufixo exigem pelo menos 5 letras (`mais` e `seis` ficam intactos):

| Terminação | Vira | Exemplo |
|---|---|---|
| `coes` | `cao` | notificacoes → notificacao |
| `oes`, `aes` | `ao` | padroes → padrao |
| `ais` | `al` | canais → canal, reais → real |
| `eis` | `el` | niveis → nivel |
| `ies` | `y` | policies → policy |
| `gens` | `gem` | mensagens → mensagem |
| `ores`, `ares` | `or`, `ar` | operadores → operador, lugares → lugar |
| `sses` | `ss` | processes → process |
| `s`, exceto `ss`, `us` e `is` | tira o `s` | wallets → wallet, tokens → token |

Status, bonus e mais ficam intactos. Ficaram de fora, de propósito, `ns`→`m` (quebraria `tokens` e `transactions`), `res`→`r` (quebraria `features`) e `zes`→`z` (quebraria `sizes`). Nesses casos, o prefixo ou a correção ainda casam as duas formas, com peso menor.

As regras são as mesmas para a consulta e para o documento, então o que importa é a consistência, não a correção linguística. Nada de stemmer completo (RSLP/Porter): ele erra mais e é mais difícil de espelhar igual em JS.

### D4. Expansão de cada termo da consulta sobre o vocabulário

Cada termo `q` (já reduzido ao radical) vira um conjunto `{termo do vocabulário: peso}`. Quando um termo cai em mais de uma regra, vale o maior peso:

| Regra | Peso |
|---|---|
| exato | 1,0 |
| sinônimo do mesmo grupo (radicalizado) | 0,8 |
| prefixo (`len(q) >= 3`, o termo começa com `q`) | 0,6 |
| correção (OSA com limite k: k=1 para 4–7 letras e k=2 para 8 ou mais; mesma primeira letra; diferença de tamanho ≤ k) | 0,4 |

Exigir a mesma primeira letra corta falsos positivos e o custo. Erros na primeira letra são raros. O vocabulário é percorrido em ordem lexicográfica, para que a soma seja feita na mesma ordem nos dois lados.

### D5. Pontuação (BM25F simplificado)

Para cada termo `q` e documento `d`:

```
tf_f   = Σ_{t ∈ E(q)} w(t) · cont_f(d, t)
tfn    = Σ_f P_f · tf_f / (1 − b + b · len_f(d) / med_f)        b = 0,75
idf(q) = ln(1 + (N − df + 0,5) / (df + 0,5))                     df = nº de docs com tfn > 0
s_q    = idf(q) · tfn · (k1 + 1) / (tfn + k1)                    k1 = 1,2
```

- `med_f` é a média do tamanho do campo entre os documentos que têm o campo.
- `N` conta nós e canvases que não estão excluídos por obsolescência.
- A cobertura é o número de termos com `tfn > 0`.

Depois de somar `Σ s_q`, entram dois ajustes:
- **bônus exato:** ×1,5 quando a sequência de termos da consulta é igual à do título, à de um apelido ou à do slug do `id`;
- **centralidade:** só para nós, ×(1 + 0,05 · ln(1 + grau)), em que o grau conta as arestas não obsoletas.

A pontuação é arredondada com `floor(x · 10⁴ + 0,5) / 10⁴`, igual nos dois lados (não com `round` do Python nem com `toFixed`). A ordenação é `(−cobertura, −pontuacao, −nivel, id)`; canvases contam como nível 0.

As constantes (`P`, os pesos de expansão, `b`, `k1`, o bônus e a centralidade) ficam num objeto `CONFIG` em cada lado. A fixture fixa o comportamento.

Alternativa rejeitada: manter a soma de pesos atual com radical e prefixo. Não resolve o caso "wallet" (os nós de benchmark repetem o termo em mais campos) e não tem noção de raridade.

### D6. Trechos

1. Escolher o campo. Os candidatos, na ordem de desempate, são: `resumo`, `descricao`, `detalhes`, texto da seção, `conteudo`, `arestas`, `apelidos`, `titulo`, `tags`. Ganha o que casar com mais termos distintos da consulta.
2. Normalizar os espaços: `[ \t\n\r\f\v]+` vira um espaço só.
3. Montar as palavras do texto original. Uma palavra é uma sequência de caracteres em que `normalizar(c)` dá `[a-z0-9]`. A palavra casa quando `radical(normalizar(palavra))` está na expansão de algum termo.
4. Cortar a janela. Com até 160 caracteres, vai o texto inteiro. Senão, a janela começa 40 caracteres antes da primeira palavra casada e termina 160 depois, ajustada às fronteiras de palavra, com `…` nas pontas cortadas.
5. Envolver as palavras casadas com `«` e `»`.

No JS, o texto é tratado como uma lista de code points (`Array.from`), para que os índices sejam iguais aos do Python mesmo com emoji. Sem nenhuma palavra casada, o trecho é o início do `resumo` ou da `descricao`.

Alternativa rejeitada: devolver offsets de destaque. Os offsets divergem entre UTF-16 e code points, e são menos legíveis para agentes.

### D7. Contrato de saída e CLI/MCP

- `servico.buscar` devolve o envelope.
- `kg buscar` ganha `--natureza`. A saída humana fica assim:

  ```
  [no] servico:enginex-wallet (n3)
      enginex-wallet: …
      › trecho
  [canvas] id
      título
      › trecho
      § seção › trecho
  ```

  Termina com "Faltando: …" quando a busca for parcial.
- O MCP `kg_buscar` ganha o parâmetro `natureza`.
- `canvas.buscar` passa a chamar `buscar_tudo` com `natureza=canvas` e devolve a lista de `resumo(doc)` acrescida de `pontuacao`, `trecho` e `secoesCasadas` (o resumo já usa `secoes` para a contagem de seções, que é mantida). A saída antiga continua compatível, só com campos a mais.
- Os chamadores internos de `busca.buscar` são revistos (`grep`) e usam o atalho de nós.

### D8. Apelidos e sinônimos no modelo

- `apelidos` é uma lista opcional no nó.
- `adicionar-no` e `atualizar-no` aceitam `--apelido` (repetível) e `--remover-apelido`; no MCP, `apelidos` e `remover_apelidos`.
- A deduplicação compara os textos normalizados e guarda a primeira grafia, sem espaços nas pontas. Um apelido igual ao título é descartado em silêncio.
- A validação segue o spec do modelo, e os apelidos passam pela verificação de segredos.
- Os apelidos ficam fora de `CAMPOS_EDITAVEIS_NO`, então mudá-los não revalida o nó. Usam o mesmo caminho do domínio, um teste `mudou_classificacao`.
- `schema.json` ganha `sinonimos: [[termo, …], …]`, e `kg validar` verifica a forma.
- O visualizador já carrega `schema.json` e passa `sinonimos` para `corpus`.
- O inspector mostra os apelidos abaixo do título.

### D9. Visualizador

- `app.js` carrega `canvas/textos.json` junto com o índice (falha vira `[]`) e monta `estado.corpus` uma vez. A busca contextual da barra lateral e a paleta usam `estado.corpus`. A paleta mostra 8 nós e 5 canvases e termina com o item "Ver todos os resultados para “q”".
- A página nova `busca.html` + `pagina-busca.js` + `pagina-busca.css` é independente do Cytoscape. Ela:
  - carrega `graph.json`, `schema.json` e `canvas/textos.json`;
  - usa `busca.js`, `temas.css` e o tema salvo do grafo;
  - recalcula a cada digitação com debounce de 120 ms;
  - mostra 20 resultados com "Mais resultados";
  - calcula as facetas reaplicando `selecionar`.

  É uma página separada, e não uma visão dentro do espaço, porque a busca é uma tarefa de leitura e listagem que não precisa do grafo renderizado. Assim ela abre rápido também no celular, e os links profundos para `index.html#sel=` e `#c=…&secao=…` já existem.
- O cartão de destaque usa as arestas do grafo para os vizinhos e `textos.json` (campo `nos`) para os canvases que citam o nó.
- `servidor.py` serve `/canvas/textos.json` nas duas formas de rota (raiz e `/<projeto>/`). `build.sh` gera o arquivo com `kg canvas textos --json`.

### D10. Fixture e qualidade

A fixture `tests/fixtures/kg_busca.json` é reescrita com:
- o grafo atual mais apelidos;
- 2 ou 3 canvases no formato de `textos.json`;
- `sinonimos`;
- consultas que exercitam plural, prefixo, correção, sinônimo, apelido, parcial, filtros, seções e trechos.

Cada consulta guarda `esperado` (ids), `pontuacoes`, `trechos` e `termosAusentes`. Os valores são gerados pelo Python, conferidos à mão e verificados nos dois lados.

Para calibrar, um script de apoio fora dos testes (`tests/apoio/qualidade_busca.py`) roda consultas reais no `data/enginex` e mostra o top 5: `wallet`, `wallets`, `walet`, `carteira`, `notificacao email`, `saldo`, `teste benchmark`. Ele não entra nos testes, porque os dados reais mudam.

## Risks / Trade-offs

- **`ln` pode diferir no último bit entre a libm do Python e o V8** → as comparações e a saída usam a pontuação arredondada em 4 casas, e a fixture pega qualquer divergência. Se aparecer uma, o arredondamento passa a ser feito também por termo.
- **Correção e prefixo podem trazer ruído** → os pesos são menores, a mesma primeira letra é obrigatória, e a regra "todos os termos primeiro" mantém os casamentos exatos à frente. A calibração usa as consultas reais.
- **Quem lia a lista JSON de `kg buscar` quebra** → o envelope está marcado como BREAKING; a skill e o README são atualizados; `canvas_buscar` continua em lista.
- **`canvas/textos.json` cresce com os canvases (~160 KB hoje)** → é carregado uma vez, sem cache só no servidor local. Se passar de alguns MB, a solução é carregar sob demanda na página de busca, sem mudar o contrato.
- **Montar o índice a cada chamada da CLI/MCP** → é barato nessa escala (dezenas de ms). O requisito de desempenho com 2.000 nós e 200 canvases é verificado por teste com corpus sintético.

## Migration Plan

Não há migração de dados: `apelidos` e `sinonimos` são opcionais. Depois do merge:
1. a skill do kg orienta os agentes a preencher `apelidos`;
2. o `schema.json` do enginex ganha alguns grupos de sinônimos óbvios (carteira/wallet, saque/withdraw, deposito/deposit, aposta/bet), revisados pelo usuário.

Para reverter, basta voltar o código. A validação anterior não rejeita campos desconhecidos, então os `apelidos` e os `sinonimos` já gravados ficam inertes e não quebram nada. O único efeito visível é que `kg buscar --json` volta a devolver uma lista.
