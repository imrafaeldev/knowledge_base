# Operação e avaliação do KG

## Como começar

```sh
kg context "contrato de pagamento" --file src/payments.rs --budget 1000
kg context --group arquitetura/persistencia
kg context --group arquitetura/persistencia --if-none-match "$ETAG"
kg health
```

No MCP use `kg_context` com `query`, `files`, `task` ou `group`. O prompt `kg-comecar` já traz o briefing. Guarde o resultado e seu `etag` juntos. Reenvie os mesmos argumentos com `ifNoneMatch`. Se vier `unchanged`, reutilize a resposta anterior. O servidor recalcula a projeção, inclusive o vencimento, antes de decidir. A comparação cobre o projeto e o conteúdo visível. Uma alteração fora desse recorte pode manter a etiqueta. Para investigar mudanças fora dele use `kg_changes` e o histórico dos itens.

O limite de 500 a 20.000 usa a estimativa de quatro bytes por token sobre o JSON compacto, incluindo entradas repetidas, relações, alertas, lacunas e metadados. O transporte MCP pode duplicar o payload em texto e `structuredContent`. A CLI imprime com indentação. Entradas que sozinhas excedem a reserva exigem menos arquivos ou um orçamento maior. A busca lexical considera até 12 candidatos, além de citações e tarefa. O campo `truncated` conta exclusões na montagem desse recorte, inclusive alertas que não couberam. `omitted` contém os IDs que couberam. Um recorte vazio não comprova ausência de conhecimento.

### Integridade durante o uso

1. Confira o projeto e a revisão da fonte aplicável. Um item ativo é elegível para consulta. Para decisões importantes confirme também a interpretação.
2. Use `files` com caminhos relativos à raiz, qualificados por repositório ou absolutos. O motor procura citações de nós e relações no mesmo grafo carregado. Confere apenas as correspondências locais. Busca textual sozinha não lê arquivos do disco. Hash de trecho deslocado preserva a evidência. Divergência, remoção ou indisponibilidade da evidência consultada isolam o item naquela leitura. A propagação usa a direção e profundidade configuradas. A aresta incidente pode exigir revisão mesmo quando o vizinho permanece ativo.
3. Use `kg_show` para examinar a causa e `kg_about_file` para selecionar linhas. Uma busca padrão na CLI ou MCP devolve identificadores e estado para itens inativos. Filtre `statuses` explicitamente para investigar. A expansão normal exige caminhos ativos. `includeObsolete` inclui caminhos inativos para auditoria. Inspeção direta, histórico e a interface de administração continuam acessíveis.
4. Para persistir divergências use a manutenção do projeto após conferir o checkout. Compare versões antes de concluir que há contradição. Se uma fonte desapareceu, restaure ou substitua a evidência. A revisão explícita falha com `SOURCE_UNVERIFIABLE` quando não consegue normalizar uma fonte local. Rever o fato como inválido continua possível.
5. Altere a afirmação se mudou. Revalide como inalterada somente após verificação. Atualizações apenas de tags ou evidências preservam o ciclo. Consultas podem gerar telemetria separada do grafo. Use `kg_pending` para investigar dependentes e `kg_health.evidence` para distinguir cobertura por fonte, hash local e estado de arestas. A presença de um hash não mede veracidade.
6. Confira duplicidades antes de gravar. Use uma afirmação verificável por nó e uma justificativa por aresta. Relacione consumidor a pré-requisito com `depends-on`, componente ao todo com `part-of`, implementação ao contrato com `implements`. Preserve versões e escopo ao dividir afirmações. Registre causalidade apenas com evidência. Veja o [guia operacional](../skills/kg/evidence.md).

### Organização e isolamento

O esquema aceita domínios em kebab-case e já possui inferência por repositório, vizinhos, tarefa e texto. O primeiro componente de `group` seleciona um domínio ou uma tag. Cada componente seguinte exige uma tag adicional. Um nó com domínio `arquitetura` e tags `persistencia`, `seguranca` aparece nos dois subgrupos. Para um grupo feito só de tags, atribua também a tag do pai. São filtros sobrepostos. Nenhum nó de classificação é materializado. Um domínio e uma tag homônimos compartilham a seleção inicial.

Para autorizar cadastro automático, defina no ambiente do processo que executa o KG, por exemplo em Linux, `KG_AUTO_ROOTS=/home/equipe/repos:/home/equipe/labs`. Use diretórios absolutos específicos. A raiz do sistema é ignorada. O cadastro ocorre na resolução do projeto e pode gravar a raiz local no banco configurado, inclusive remoto. Sem a variável não há cadastro automático. Projeto explícito e raiz cadastrada têm prioridade. Uma pasta com nome igual ao de um projeto vinculado a outra raiz exige escolha explícita.

Um repositório Git autorizado recebe um nome derivado da pasta e de 12 dígitos hexadecimais de SHA-256 do caminho canônico principal. A criação concorrente só é aceita se a raiz gravada coincidir. Subdiretórios do monorepo compartilham a raiz registrada. Worktrees vinculadas exigem metadados Git e checkout principal dentro das raízes autorizadas. O processo iniciado na worktree usa as fontes locais dela, salvo `KG_ROOT`. Em hosts que mudam o diretório por evento, confira a raiz efetiva antes de revisar. Não execute manutenção global a partir de uma branch divergente sem avaliar o impacto no grafo compartilhado.

O resolvedor não consulta o remoto nem grava credenciais. Clones e mudanças de caminho exigem conciliação explícita. Para um contrato entre projetos, consulte separadamente o produtor e o consumidor com `project` e compare versão, evento e evidências. Não existe união automática de grafos. O argumento de projeto seleciona o destino e não substitui controle de acesso ao banco.

## Segunda etapa de recuperação

### Consultar contratos em mais de um projeto

No ambiente do processo do KG, `KG_CONTEXT_LINKS=app=identity,app=billing` permite que uma consulta conjunta iniciada em `app` inclua `identity` e `billing`. Cada par é direcional, sem curingas ou transitividade. A configuração é lida na inicialização. O padrão é uma lista vazia. A opção MCP `kg_projects` com `{"linkedOnly":true}` retorna nomes e revisões do projeto padrão e dos pares cadastrados sem carregar cada grafo, listar raízes ou contar documentos.

```sh
kg --project app context --group contract-login --also identity --budget 1800
```

No MCP envie `{"project":"app","group":"contract-login","also":["identity"],"budget":1800}` a `kg_context`. O resultado separa os projetos em `projects`. Referencie cada fato pelo par projeto e ID. Use a mesma tag de contrato nas duas pontas e compare versões no produtor e no consumidor. A inclusão é explícita e não gera arestas ou cópias persistidas.

São aceitos até três pares adicionais. O orçamento é dividido igualmente após reservar o envelope e exige pelo menos 500 por projeto. A chamada rejeita destinos repetidos, não autorizados, arquivos, tarefa, ranking adaptativo e deltas parciais. Aceita `ifNoneMatch` para o conjunto. Cada projeto é lido separadamente, sem transação entre bancos. O controle limita a composição do briefing. Permissões de leitura direta de outros projetos permanecem as do armazenamento e do host. Não use esta opção como isolamento entre clientes.

### Reutilizar entradas de uma leitura anterior

1. No mesmo servidor MCP, envie `{"group":"clients","delta":true}`. Guarde a resposta completa.
2. Repita com `delta: true` e `ifNoneMatch` igual ao `etag` retido. Uma resposta com `unchanged` autoriza reutilizar a anterior. Uma resposta completa a substitui.
3. Quando houver `deltaFrom`, confira a etiqueta da base. Para cada lista `nodes`, `relations` e `attention`, substitua cada inteiro pelo item da mesma lista anterior naquele índice, começando em zero. Mantenha objetos literais, a ordem nova e somente as entradas presentes. Não concatene listas. Copie os demais campos novos e descarte `deltaFrom` e `patchTokens`. Em caso de perda da base, repita sem validador.
4. Na CLI, salve um briefing completo e use `kg context --group clients --previous briefing.json`. O motor confere o conteúdo e o projeto. Um patch ainda não reconstruído não serve como base.

O motor recalcula a elegibilidade, inclusive alterações que removem confiança. Só envia o delta se for menor. O cache guarda impressões SHA-256 e posições de até 64 projeções por instância, sem corpos de fatos. Reiniciar ou perder a entrada leva a uma leitura completa quando o conteúdo mudou. `estimatedTokens` descreve a reconstrução e `patchTokens` estima o delta em bytes divididos por quatro com arredondamento para cima.

### Revisar conflitos e agrupamentos

- `kg_health.contradictions` indica os nós sinalizados e até 12 exemplos. Obrigações opostas com o mesmo sujeito e predicado, tipo, domínio e conjunto de tags fora da tarefa entram em quarentena derivada. O detector reconhece formas explícitas de `deve` e `must` com negação. Não interpreta sinônimos, ironia, exceções implícitas ou versões escritas de formas diferentes. Os dois lados ficam disponíveis para investigação com `kg_show`. A suspeita se propaga no recorte conforme a política de dependências. Apenas ler não grava revisão. Vencimento não resolve divergência. Confronte as fontes antes de corrigir texto, esclarecer escopo ou invalidar um fato.
- Em séries, a chave é métrica, alvo, instante normalizado em UTC, ambiente e condições. Valores divergentes para a mesma chave ficam em `conflicts`, fora de `best`, `last` e variações. O padrão considera apenas portadores ativos. Corrija a observação no portador original após conferir as fontes. O detalhe dos portadores continua disponível por ID.
- `kg_health.emergingGroups` sugere até 12 agrupamentos com três ou mais origens ativas distintas ligadas ao mesmo destino por `depends-on`, `implements`, `calls`, `consumes` ou `part-of`. Use `kg context --group '@depends-on/module:router'` para recuperar a âncora e seus dependentes diretos. A contagem exclui a âncora. Relações suspeitas e `related-to` não contam. Registre uma tag manual apenas se o agrupamento representar um conceito durável.
- Com `adaptive: true` ou `--adaptive`, a ordenação usa o saldo de avaliações apenas para desempatar candidatos de mesma cobertura, pontuação e nível nos 12 primeiros resultados lexicais. A última avaliação por autor declarado conta uma vez. Exige pelo menos dois autores e considera as últimas 512 avaliações do projeto em até 30 dias, vinculadas ao conteúdo e às fontes avaliadas. Uma alteração de texto torna votos antigos inelegíveis. Avaliações legadas sem assinatura de conteúdo são ignoradas. `KG_TELEMETRY=0` desativa o uso desses votos. Não há treino de modelo ou promoção de confiança. Nomes de autores não autenticam pessoas.

## Diagnóstico e prioridades

| Prioridade | Evidência e decisão | Custo ou risco residual |
| --- | --- | --- |
| Alta | O orçamento antigo somava só os nós. Havia até 40 relações sem estado. O motor agora limita o envelope e separa os alertas antes da entrega. | Menos nós por resposta curta. É preciso medir a tarefa completa quando há expansão. |
| Alta | O ciclo promovia uma alteração de tag a revisão e tolerava falha de fonte durante a revalidação. Os testes de evidência reproduzem o problema. | A confirmação semântica ainda depende de quem revisa. |
| Alta | MCP e hooks escolhiam projeto com algoritmos duplicados. Um diretório desconhecido podia coincidir por nome. | A autorização é local. Compartilhar identidade entre clones exigiria vínculos autorizados e auditáveis. |
| Média | O prompt inicial carregava até cinco resources completos. O hook deduplicava pelo caminho mesmo depois de drift. Agora o prompt usa o briefing e o hook compara a projeção. | A leitura condicional reduz transmissão. Ainda há custo de montar o grafo e o índice lexical temporário. |
| Média | O frontend e a busca facetada podiam promover fatos vencidos. O destaque duplicava a primeira linha. | A lista de inspeção continua exibindo estados e conteúdo. Snapshots offline podem estar atrasados. |
| Média | As cópias em `skills/kg` usavam nomes antigos. O exemplo de lote com strings falhou no próprio ensaio. | A CLI incorpora `crates/kg-cli/assets/skill`. Distribua os mesmos arquivos e rode o teste de paridade. Instalações em máquinas existentes exigem atualização. |

A arquitetura mantém `kg-core` para invariantes, `kg-engine` para leituras e operações, `kg-store` para persistência e controle otimista por revisão. A CLI e o servidor MCP chamam o mesmo motor. HTTP e PWA usam também busca facetada e snapshots. O suporte a revisão otimista protege a persistência contra conflitos de gravação. Um agente ainda pode reenviar uma decisão baseada em leitura antiga. Ao reconciliar trabalho concorrente compare as fontes e a revisão antes de repetir um lote. Nenhuma migração ou modificação de contrato normativo foi necessária.

### Hipóteses que ainda precisam de validação

- **Ranking, memória e prefetch.** Usar frequência bruta como confiança favoreceria hubs e páginas repetidas. Compare consultas rotuladas, diversidade e acerto entre os cinco primeiros resultados antes de treinar com avaliações `useful` e `misleading`. Meça também bytes de prefetch descartados. O ensaio atual não mede precisão geral.
- **Drift e impacto.** Compare extrações estruturais de endpoints, tabelas e eventos com o histórico e as Specs. Uma alteração de commit é um sinal para selecionar fontes. O hash do trecho reduz invalidações por edições vizinhas. Contradições exigem separar versão, ambiente e escopo antes de automatizar bloqueios.
- **Manutenção.** Acompanhe séries de cobertura, alertas, revisões e órfãos por projeto. Um aumento de isolados pode representar conhecimento novo legítimo. Revise pares candidatos com as evidências, valide referências e preserve o histórico antes de fundir. Não há fusão ou divisão automática.
- **Deltas e múltiplos agentes.** A etiqueta evita armazenar contexto privado por sessão. O delta preserva exclusões e revogações de confiança pela substituição completa das listas. Use o registro de Changes e os leases de orquestração para trabalho normativo. Não há agendador novo nem replicação transversal automática.

## Ensaio da primeira etapa

A tabela abaixo registra a primeira etapa antes da inclusão dos deltas e da expansão do schema. Execute na raiz da versão correspondente. O script lê a skill do checkout. Para comparar com `fa05d13`, use uma cópia separada dessa revisão com o mesmo script e omita `--check` na baseline. Use Git, Python 3, Rust estável e um diretório temporário gravável. Não há chamada a provedor de modelos.

```sh
CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 cargo build --locked -p kg-cli
python3 scripts/context_bench.py target/debug/kg --check
python3 scripts/test_discovery.py
python3 scripts/test_evidence.py
cargo test --locked --workspace
cd apps/web
npm run build
npx --no-install vitest run src/views/search/model.test.ts src/merge.test.ts
```

O cenário cria SQLite temporário com 24 nós e 23 arestas. Uma revisão semântica no centro torna as relações incidentes e um dependente suspeitos. A tarefa consulta Router e repete a consulta, aproveitando a etiqueta quando disponível. O custo parcial da tarefa soma a skill inicial, a declaração de uma ferramenta, os dois argumentos e os dois payloads compactos em UTF-8. Não inclui raciocínio, resposta final, preâmbulo do host nem as demais ferramentas. O catálogo é medido separadamente. As duas leituras na linha de transporte contam os objetos de resultado MCP, incluindo texto e structuredContent.

| Medição local | fa05d13 | Após a mudança |
| --- | ---: | ---: |
| Ferramentas | 79 | 79 |
| Catálogo em bytes | 64.428 | 58.087 |
| Declaração de kg_context em bytes | 837 | 599 |
| SKILL.md em bytes | 7.896 | 1.998 |
| Primeiro payload com budget 500 em bytes | 7.791 | 1.916 |
| Estimativa informada pelo motor | 488 | 479 |
| Estimativa recalculada com teto de bytes / 4 | 1.948 | 479 |
| Repetição com budget 500 em bytes | 7.791 | 44 |
| Transporte de duas leituras com budget 500 em bytes | 32.836 | 4.314 |
| Nós ativos entregues com budget 500 | 9 | 6 |
| Nós suspeitos expostos em nodes | 1 | 0 |
| Relações suspeitas expostas em relations | 23 | 0 |
| Tarefa com budget 500 em bytes | 24.377 | 4.652 |
| Nós ativos entregues com budget 3.000 | 11 | 11 |
| Tarefa com budget 3.000 em bytes | 25.053 | 8.662 |
| Mediana das medianas de releitura com budget 500 | 13,453 ms | 7,791 ms |

Foram cinco execuções alternadas por versão e 21 releituras por processo local em debug. As medianas variaram entre 8,220 e 14,252 ms antes e 5,563 e 9,675 ms depois. A variação não permite projetar latência em produção. Os bytes caíram 65,4% com 11 ativos em ambos os recortes. Com 500, a economia inclui a redução de cobertura. A baseline ultrapassava o orçamento. O teste não mede tokens de um tokenizer real, qualidade em um corpus rotulado nem economia contra uma investigação manual do código. As integrações de Neon, Supabase e Turso requerem bancos dedicados e ficaram fora deste ensaio.

## Ensaio da segunda etapa

A comparação usa o binário e a skill locais preservados ao início desta etapa e o binário recompilado ao final. O teste executa duas consultas Router com orçamento de 3.000, mantendo 11 nós ativos. No cenário com alteração, uma escrita externa substitui o resumo do nó central entre as duas consultas. O teste reconstrói as três listas e as compara com a consulta completa. O segundo teste também compara o objeto inteiro e a remoção de um item invalidado.

```sh
cargo build --locked -p kg-cli
uv run --no-project --with tiktoken==0.14.0 python scripts/context_bench.py target/debug/kg --check --tokens
uv run --no-project --with tiktoken==0.14.0 python scripts/test_context_v2.py target/debug/kg --tokens
```

Para medir outro binário compatível, substitua o caminho e passe `--skill caminho/SKILL.md` ao primeiro script. Sem `--tokens` ambos usam apenas a biblioteca padrão de Python. A contagem opcional usa `o200k_base` localmente, com cada string ou objeto JSON compacto tokenizado separadamente. Inclui SKILL.md, a declaração de kg_context, os argumentos e os payloads de duas consultas. Exclui a escrita que simula a mudança externa, o envelope JSON-RPC, instruções do host, arquivos opcionais de referência e geração da resposta final. Estes valores não são consumo faturado nem demonstram economia contra leitura direta de código.

| Tokens no cenário Router | Primeira etapa | Segunda etapa |
| --- | ---: | ---: |
| Skill e schema da ferramenta | 568 | 556 |
| Duas leituras sem alteração | 2.104 | 2.092 |
| Duas leituras com um resumo alterado | 3.555 | 2.286 |
| Só o segundo payload após alteração | 1.473 | 208 |

O custo das duas leituras com alteração caiu 35,7%. A declaração da ferramenta cresceu de 599 para 800 bytes. A skill inicial caiu de 1.998 para 1.753 bytes. O catálogo continua com 79 ferramentas. O segundo cenário, em um grupo com oito consumidores, reduziu o payload alterado de 1.534 para 470 bytes. O custo de duas chamadas nesse grupo, contando apenas argumentos e respostas, foi de 754 para 552 tokens. Para uma única consulta ou um recorte que mudou integralmente, o delta pode não compensar.
