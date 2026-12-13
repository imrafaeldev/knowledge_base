# Backlog acionável da auditoria de UX

Proposta para triagem; não é aprovação de execução. Evidências [E01–E12](UX-AUDIT.md#método-e-força-da-evidência); destinos e significado dos contextos em [IA](INFORMATION-ARCHITECTURE.md); contratos em [navegação](NAVIGATION-AUDIT.md). Esforço relativo: **S** correção localizada; **M** norma compartilhada ou fluxo com fixtures; **L** várias superfícies/integração. Prioridades: **P0** impeditivo/crítico; **P1** estrutural/alto impacto; **P2** relevante; **P3** evolução. Nenhum P0 foi reproduzido. **Q** quick win; **E** estrutural; **V** validar antes de comprometimento. Critérios abaixo descrevem o comportamento a verificar, não resultados já obtidos. Caminhos com prefixo `web/` referem-se a `apps/web/src/`.

## Épico A — destinos, contexto e continuidade

### NAV-01 — Estabilizar os destinos e retirar ações do menu de navegação
**Categoria / alvo:** navegação responsiva · casca/Grafo. **Prioridade / esforço:** P1 · M · E. **Dependências:** nenhuma; reutilizar agrupamento de IA-03 quando entregue.

**Problema e evidência:** E09: em 390 px a barra do Grafo substitui destinos por Explorar/Detalhes/Canvas e repete controles do palco; em 1024 px há só um rótulo visível no header. **Impacto / causa:** encontrar a mesma tela exige reaprender a navegação; `MOBILE_NAV_OF`, extras e breakpoints misturam destino e comando.

**Correção / arquivos:** `web/screens.tsx`, `components/Shell.tsx`, `styles.css`, `views/graph/{Header,Mobile}.tsx`. Barra móvel persistente Início/Explorar/Buscar/Trabalho/Mais; “Mais” apresenta Atividade e demais destinos. Controles de visão e detalhe ficam no Grafo, com uma entrada principal por ação/estado. Desktop mostra destinos essenciais rotulados; menu Mais recebe excedentes sem cortar foco.

**Aceite:** a 320/390 px, Busca e Grafo mantêm mesma ordem de destinos, Revisão e Canvas alcançáveis em até duas ativações; há uma entrada principal visível para a folha de filtros; a 768/1024/1440 px rótulos primários não dependem de hover, sem overflow do menu; teclado alcança e sai de Mais.

### NAV-02 — Definir troca de projeto e recuperação do estado anterior
**Categoria / alvo:** contexto · seletor. **Prioridade / esforço:** P2 · M · E. **Dependências:** NAV-04 para persistência compartilhada; pode começar com política de fallback e testes separados.

**Problema e evidência:** E02: troca preserva o nome da tela, mas limpa query/argumento, inclusive ao voltar ao projeto anterior pelo seletor. **Impacto / causa:** refazer investigação; `ProjectPicker` constrói `href` sem memória de projeto nem política por tipo de rota.

**Correção / arquivos:** `web/components/Shell.tsx`, `router.ts`. Ao trocar, regularizar tela de detalhe para o índice equivalente; salvar estado de lista permitido por projeto/sessão e nunca reutilizar seleção em outro projeto.

**Aceite:** A Busca com facetas → B não exibe `q`/filtros de A → seletor de volta a A restaura consulta; partir de detalhe de A leva ao índice equivalente de B sem ID órfão; Voltar nativo continua cronológico.

### NAV-03 — Resolver destino do evento por natureza
**Categoria / alvo:** defeito funcional · Diário/atividade. **Prioridade / esforço:** P1 · S · Q. **Dependências:** nenhuma.

**Problema e evidência:** E04: Canvas e Change clicáveis no Diário vão para `graph?sel=<id>`; o Canvas abre “Não está no grafo”. **Impacto / causa:** trilha de auditoria quebrada; `JournalList` aplica `nodeHref` incondicionalmente.

**Correção / arquivos:** `web/views/Lists.tsx`, `router.ts`, `views/home/HomeView.tsx`, `api.ts` e `crates/kg-server/src/routes/data.rs` se faltar metadado. Usar natureza + ID + projeto para apontar nó/aresta, Canvas, tarefa, Spec ou Change. Para eventos sem destino suportado ou removidos, exibir texto/estado em vez de link incorreto. Reaproveitar o mapeamento onde o feed produz links.

**Aceite:** fixture com nós, arestas (ID com `|`), Canvas e Change abre cada destino correto; se houver evento de tarefa/Spec roteável, usar seus índices/detalhes conforme contrato; evento desconhecido não vira link ao Grafo; Voltar restaura período/filtro.

### NAV-04 — Padronizar retorno contextual e compatibilidade de links
**Categoria / alvo:** contrato de rotas · detalhes/folhas/índices. **Prioridade / esforço:** P1 · L · E. **Dependências:** nenhuma.

**Problema e evidência:** E02/E05/E09 + `router.ts`, `layers.ts`, `Shell.tsx:22–34`: três históricos legítimos sem contrato uniforme; volta muda por origem, rolagem é zerada na troca, páginas profundas têm caminhos próprios. **Impacto / causa:** perder posição e seleção ao explorar registros relacionados.

**Correção / arquivos:** `web/router.ts`, `layers.ts`, `components/Shell.tsx`, detalhes em `views/{canvas,tasks,changes,graph}`. Contrato por tipo: navegação intencional `push`, edição transitória `replace`, folha consumida primeiro, origem validada no mesmo projeto, breadcrumb canônico independente do histórico. Preservar aliases e hash legado.

**Aceite:** link direto/reload/Voltar/Avançar de nó, aresta, Canvas com revisão, tarefa com seção, Spec com requisito e Change com revisão; origem externa ausente vai ao índice; Back fecha folha com foco no disparador quando possível; links `#sel=`, `#c=`, `#t=` e aliases continuam resolvendo.

### NAV-05 — Reposicionar administração local e esclarecer a ligação ao MCP
**Categoria / alvo:** escopo · Configuração/painel. **Prioridade / esforço:** P1 · M · E. **Dependências:** NAV-01 para destino final; copy e diagnóstico independentes.

**Problema e evidência:** E10: Configuração está sob projeto, painel é outra origem e perfis envolvem máquina/override. **Impacto / causa:** usuário pode procurar instalação MCP no local de edição dos modelos ou supor efeito só no projeto.

**Correção / arquivos:** `web/components/Shell.tsx`, `screens.tsx`, `views/Config.tsx`, `views/config/{Connect,Apply}.tsx`, `README.md`. Abrir “Administração local → Agentes e MCP”; mostrar host, perfil padrão/override e etapa de registro/diagnóstico MCP; preservar origem loopback e URL `config` antiga.

**Aceite:** abrir pela casca ou link legado; copy separa registrar MCP, testar conexão e aplicar perfis; sem painel há ação clara e sem token exposto no texto/status; plano identifica host/projeto/arquivos; sem alteração de permissões.

### NAV-06 — Dar alcance de projeto à paleta com comandos identificados
**Categoria / alvo:** eficiência de teclado · casca/Grafo. **Prioridade / esforço:** P2 · M · E. **Dependências:** NAV-01 (vocabulário).

**Problema e evidência:** E05/C: `Ctrl+K` existe no Grafo, `/` na Busca, sem atalho geral de destino. **Impacto / causa:** trocar de seção interrompe fluxo; paleta é montada apenas com `GraphView`.

**Correção / arquivos:** `web/components/Shell.tsx`, `views/graph/{Dialogs,commands}.tsx` (`commands.ts`), `views/search/SearchView.tsx`. Ação global de projeto separa “Ir para”, “Encontrar” e ações do contexto; preserve comandos próprios do Grafo e atalhos do navegador.

**Aceite:** atalho visível e acionável em Início/Busca/Canvas/Grafo; teclas de letra não interferem em textarea; Escape restaura foco; opções têm rótulo/escopo; comando destrutivo nunca executa direto da lista.

## Épico B — encontrar e compreender

### SEA-01 — Nunca apresentar resultados antigos como resposta da nova busca
**Categoria / alvo:** defeito funcional · Busca. **Prioridade / esforço:** P1 · S · Q. **Dependências:** nenhuma.

**Problema e evidência:** E03: após 503, os dois resultados de `gateway` foram rotulados com um termo diferente. **Impacto / causa:** usuário decide com dados falsamente atuais; `useLatest` mantém relatório sem chave e `main.error` é oculto com relatório anterior.

**Correção / arquivos:** `web/views/search/SearchView.tsx`, `data.ts` se necessário. Carregar relatório junto da chave projeto/termo/filtros; durante atualização manter a lista rotulada pela chave anterior ou escondê-la; falha exibe Retry sem trocar a contagem.

**Aceite:** busca A válida → B com 503 nunca exibe `N resultados para B` com dados de A; falha e Retry visíveis e anunciados; reversão A recupera cache correspondente; troca de projeto nunca recicla relatório alheio.

### SEA-02 — Preservar consultas confirmadas no histórico
**Categoria / alvo:** histórico · Busca. **Prioridade / esforço:** P2 · S · Q. **Dependências:** nenhuma; alinhar com NAV-04.

**Problema e evidência:** E02: debounce substitui a URL, Enter igual retorna cedo no router; Back sai da Busca em vez de recuperar o termo confirmado. **Impacto / causa:** perda de série de pesquisa.

**Correção / arquivos:** `web/views/search/SearchView.tsx`, `router.ts`. Separar texto/preview do checkpoint de consulta confirmada e URL compartilhável; um Enter distinto cria uma entrada, repetir Enter não.

**Aceite:** digitar A, aguardar, Enter; digitar B, aguardar, Enter; Back → A e Forward → B, sem entrada por tecla. Busca A → Grafo → Back continua preservando q/facetas.

### SEA-03 — Distinguir busca geral, localizar no grafo e destaque de resultado
**Categoria / alvo:** descoberta · Busca/cabeçalho Grafo. **Prioridade / esforço:** P2 · S · Q. **Dependências:** nenhuma.

**Problema e evidência:** E02/E09 e rodada anterior: dois campos com nomes próximos; o destaque duplicava o resultado único na rodada anterior. E03 confirmou que a duplicação não reapareceu no rebuild com mudança concorrente do workspace. **Impacto / causa:** a busca de projeto e a localização no grafo continuam pouco diferenciadas; preservar o comportamento atual do destaque.

**Correção / arquivos:** `web/views/search/{SearchView,Featured,Results}.tsx`, `views/graph/Header.tsx`, `i18n.ts`. Rótulos com escopo; um resultado, uma representação navegável; ações vizinhança/abrir continuam disponíveis; expor facetas ativas.

**Aceite:** fixture com uma correspondência cria só uma ocorrência navegável; com mais, ranking e contagens continuam coerentes; navegação por setas/Enter não perde primeiro resultado; celular não repete cartão antes da lista.

### GRA-01 — Aumentar o palco em notebook e corrigir overflow lateral
**Categoria / alvo:** responsividade · Grafo desktop. **Prioridade / esforço:** P1 · M · E. **Dependências:** nenhuma.

**Problema e evidência:** E09: 380 px de palco a 1024 px, painel esquerdo tem overflow horizontal na rodada visual. **Impacto / causa:** os painéis competem com o conteúdo; larguras mínimas e disposição simultânea.

**Correção / arquivos:** `web/styles/graph.css`, `views/GraphView.tsx`, `graph/{Sidebar,Inspector,Stage}.tsx`. Em 768–1099 px, abrir apenas um painel lateral de cada vez por padrão, com restauração e modo foco; permitir quebra de conteúdo e scroll vertical.

**Aceite:** a 1024 px, palco inicial ≥ 550 CSS px sem zoom; a 1440 px, sem scroll horizontal na sidebar com os controles padrões e palavras longas; foco pode abrir/fechar painéis por teclado e não reinicia seleção ou filtros.

### GRA-02 — Separar investigar, filtrar e configurar a apresentação
**Categoria / alvo:** arquitetura cognitiva · Sidebar/folha. **Prioridade / esforço:** P1 · M · E. **Dependências:** NAV-01 para localização mobile; estrutura desktop independente.

**Problema e evidência:** E05/E09: modos, lentes, filtros, minimapa e estilos estão na mesma superfície; Mini­mapa não renderiza no mobile (`Stage.tsx`). **Impacto / causa:** decisão de conteúdo compete com decoração e opções inaplicáveis.

**Correção / arquivos:** `web/views/graph/{Sidebar,Header,Stage}.tsx`, `GraphView.tsx`, `styles/graph.css`. Grupos “Modo”, “Recorte” e “Aparência”; recorte mostra contagem, chips e opção limpar; opções indisponíveis não entram no dispositivo; legenda atrelada à lente.

**Aceite:** 390 px: Explorar apresenta modo e filtros rápidos antes dos ajustes, com total ativo; nenhuma opção de minimapa quando indisponível; filtros continuam serializados e limpar não muda layout/seleção; indicação explica seleção forçada fora do recorte.

### GRA-03 — Oferecer exploração progressiva com orientação e direção
**Categoria / alvo:** interação · dependências, caminhos, subgrafos e trilhas. **Prioridade / esforço:** P1 · L · E. **Dependências:** GRA-02, NAV-04.

**Problema e evidência:** E05: dependências corretas são exibidas dentro de `modo=impacto`; categorias próximas repetem ação/aba, modos e agrupamentos não explicam mudança de escopo. **Impacto / causa:** custo para interpretar direção, voltar ao mapa e entender item escondido.

**Correção / arquivos:** `web/views/GraphView.tsx`, `views/graph/{Inspector,Stage,Trails,Sidebar}.tsx`, `views/graph/{model,state}.ts`. Barra de contexto com pergunta, direção, origem, profundidade/visíveis; chegada por grupo/trilha preserva visão anterior; expandir vizinhança incremental, sem mudar significado do modelo.

**Aceite:** cadeia de três nós mostra 1 direto e 1 transitivo no sentido correto; inverter direção não troca nomenclatura das arestas; limpar modo restaura visão anterior; selecionar aresta, nó vizinho e voltar preserva recorte; trilha pode sair e retomar passo.

### GRA-04 — Criar uma alternativa textual equivalente ao canvas gráfico
**Categoria / alvo:** acessibilidade · Grafo. **Prioridade / esforço:** P1 · L · E. **Dependências:** GRA-02 e UI-01.

**Problema e evidência:** E05/C: `Stage.tsx` fornece um canvas/área de aplicação com teclado e filtros; não fornece alternativa que liste nós/arestas do mesmo recorte com navegação semântica. **Impacto / causa:** usuários de leitor de tela e de teclado têm acesso desigual ao conjunto.

**Correção / arquivos:** `web/views/graph/{Stage,Inspector}.tsx`, `GraphView.tsx`, `components/ui.tsx`. Alternância “Mapa | Lista” usando o mesmo conjunto visível/selecionado, agrupado com controles acessíveis; fontes, status e tipo da relação em texto.

**Aceite:** por teclado e leitor de tela, abrir um nó e uma aresta, mudar filtro e acessar fonte; a seleção mantém identidade ao alternar. Limitar/paginar listas sem esconder o total; testar movimento reduzido e zoom 200%.

### GRA-05 — Separar validade, confiança, fonte e prazo na leitura
**Categoria / alvo:** explicabilidade · Grafo/Canvas/Revisão. **Prioridade / esforço:** P2 · M · E. **Dependências:** GRA-02.

**Problema e evidência:** E05/E06: a aresta tem ciclo, tipo e status; motivo técnico aparece na fila enquanto Canvas só resume apoio suspeito. **Impacto / causa:** usuários podem tratar cor, atraso ou suspeita como a mesma informação.

**Correção / arquivos:** `web/views/graph/{Inspector,Sidebar}.tsx`, `views/Lists.tsx`, `views/canvas/CanvasReader.tsx`, `components/common.tsx`. Mostrar status com motivo, fonte acionável, última revisão e próxima revisão separados; legenda explica lente sem inferir validade.

**Aceite:** suspeita por dependência distingue “fonte mudou” de “vizinho mudou”; nó, aresta e Canvas associado oferecem caminho à evidência disponível; tema claro/escuro e cores desativadas mantêm significado.

## Épico C — escrever, revisar e executar

### EDT-01 — Colocar “Novo nó” e “Nova relação” no contexto do Grafo
**Categoria / alvo:** criação · Grafo/editor. **Prioridade / esforço:** P1 · M · E. **Dependências:** nenhuma; preservar o motor offline.

**Problema e evidência:** E07: nó/aresta têm edição contextual, mas criação exige Editar → baixar → Nova edição e seletor. **Impacto / causa:** difícil atribuir origem e escrever pela primeira vez; formulário parametrizado por entidade não é acionado a partir da intenção.

**Correção / arquivos:** `web/components/SyncCenter.tsx`, `views/graph/{Inspector,Dialogs}.tsx`, `GraphView.tsx`, `styles/graph.css`. Reutilizar abertura contextual do editor, escolher entidade/operação e pré-preencher origem quando apropriado; explicar requisito de cópia local e retomar intenção após download.

**Aceite:** Novo nó e Relacionar estão acessíveis no projeto e seleção correspondentes; relação aberta no nó A sugere A e permite selecionar B; voltar do download abre o formulário certo, sem dupla criação; fluxo atual e teste offline passam.

### EDT-02 — Dar confirmação por efeito a invalidar, remover, fechar e cancelar
**Categoria / alvo:** prevenção de erro · editor e workflow. **Prioridade / esforço:** P1 · M · E. **Dependências:** nenhuma.

**Problema e evidência:** E11: o envio de “Salvar localmente” invalidou a fixture sem confirmação; o mesmo rótulo atende operações de efeitos distintos. Aprovação/arquivamento já confirmam via `confirm`. **Impacto / causa:** possível disparo não intencional de invalidar/remover/fechar/cancelar, com aplicação pela fila. `routes/sync.rs` invalida em vez de apagar nó/aresta.

**Correção / arquivos:** `web/components/SyncCenter.tsx`, `components/sync.css`, `crates/kg-server/src/routes/sync.rs` somente para metadados se necessário. Estado de confirmação com alvo/projeto/revisão e efeito adequado; separar invalidar de apagar, manter requisitos explícitos de aprovação e arquivamento.

**Aceite:** cancelar a confirmação não enfileira; confirmar invalidação cria uma operação e explica obsolescência; remover Canvas, fechar tarefa e cancelar Change têm rótulos próprios; guardas de revisão/permissão não mudam; testar fixture descartável offline e online.

### EDT-03 — Oferecer criação de Canvas com bloco simples guiado
**Categoria / alvo:** autoria · Galeria/leitor. **Prioridade / esforço:** P2 · M · E. **Dependências:** EDT-01 pode fornecer o padrão de abertura, não é requisito de backend.

**Problema e evidência:** E07: Canvas foi criado pela seleção de entidade e JSON de blocos; galeria não inicia o fluxo. **Impacto / causa:** autoria requer conhecer DSL para começar.

**Correção / arquivos:** `web/views/canvas/{CanvasGallery,CanvasReader}.tsx`, `components/SyncCenter.tsx`, `canvas/`. “Novo Canvas” abre título, descrição, vínculo e bloco Markdown/destaque simples; manter modo avançado e validação da DSL.

**Aceite:** criar título/bloco/vínculo sem digitar JSON, abrir o leitor após confirmação; documento avançado antigo reabre sem perda de blocos; erro de validação aponta campo.

### EDT-04 — Diferenciar rascunho local, fila, confirmação e conflito
**Categoria / alvo:** feedback · PWA. **Prioridade / esforço:** P1 · M · E. **Dependências:** nenhuma.

**Problema e evidência:** E07: submit diz “Salvo neste dispositivo”; sessão tem contador, cursor e resolução, mas estados não explicam publicação. **Impacto / causa:** pessoa compartilha resultado ainda indisponível ou repete ação; estado local e remoto não têm vocabulário visível estável.

**Correção / arquivos:** `web/components/SyncCenter.tsx`, `snapshots.ts`, `offline.ts`, `components/Shell.tsx`. Mostrar rascunho local, aguarda envio, confirmado no projeto, falhou e conflito. Separar entrada “Editar” do indicador “Sincronização”, sem duplicar a fila.

**Aceite:** criar offline, recarregar, reconectar e resolver conflito mostra transições certas; “confirmado” só após confirmação do backend; 2 abas não exibem confirmação divergente após refresh; teste offline existente e reprodução de conflito por campo passam.

### EDT-05 — Gerenciar vínculos de tarefa no dossiê
**Categoria / alvo:** workflow · Tarefas. **Prioridade / esforço:** P2 · M · E. **Dependências:** EDT-02 para confirmação de fechamento; criar/vincular pode sair antes.

**Problema e evidência:** E07: criação e fechamento funcionam no editor; o ID `tarefa-ui` é exibido como `ui` após normalização, sem retorno com o ID canônico. O dossiê mostra relações e Markdown, mas não inicia vínculo/fechamento. **Impacto / causa:** procurar a tarefa por ID de novo, perder o objeto após criar e confundir com tarefa de Change.

**Correção / arquivos:** `web/views/tasks/{TasksIndex,TaskPage,Parts}.tsx`, `components/SyncCenter.tsx`. Adicionar Nova tarefa, Vincular conhecimento/Canvas/Spec e Fechar dossiê, reutilizando o motor e distinguindo console de execução da Change.

**Aceite:** da lista criar e oferecer link para ID canônico (inclusive entrada `tarefa-…`), no detalhe escolher vínculo e reler a seção, fechar com efeito explícito, voltar com filtro anterior; aliases aceitos e vínculos existentes preservados.

### GOV-01 — Fechar a jornada de revisão de nó/aresta
**Categoria / alvo:** ciclo de vida · Revisão/Grafo. **Prioridade / esforço:** P1 · L · E. **Dependências:** GRA-05 para linguagem comum; definir contrato seguro com mantenedor antes de expor mutação web.

**Problema e evidência:** E06: lista de suspeitos abre a inspeção, mas `revalidate` fica fora do percurso; patch/edit não é revisão. **Impacto / causa:** tarefa de governança exige alternar ferramenta e reconstruir o contexto.

**Correção / arquivos:** `web/views/Lists.tsx`, `views/graph/Inspector.tsx`, `api.ts`, `crates/kg-server/src/routes/sync.rs`, API/engine de revisão. Expor evidência e decisão com `unchanged`/`changed`/`invalid` somente se a operação autorizada tiver revisão esperada e consequência explícita; enquanto isso, handoff CLI com item copiado.

**Aceite:** criar suspeita sintética, ver motivo/fonte, revalidar “sem alteração”, preservar a posição na fila e atualizar status; revisão concorrente mostra conflito; não se confunde com alteração de campos; efeitos de alteração/invalidação ficam explícitos.

### GOV-02 — Contextualizar próximo passo da Change por revisão
**Categoria / alvo:** governança · Change/Spec. **Prioridade / esforço:** P1 · L · E. **Dependências:** EDT-02, NAV-04; validar baseline/Change antes de implementar.

**Problema e evidência:** E08/E11: dossiê mostra estado/revisão, enquanto execução fica no seletor `Fluxo de Change`; a aprovação humana pode ser apresentada fora de contexto suficiente. **Impacto / causa:** reentrada de IDs e incerteza de qual revisão se confirma.

**Correção / arquivos:** `web/views/changes/{ChangePage,Specs,Chrome}.tsx`, `components/SyncCenter.tsx`, `api.ts`; reutilizar estado/transições do motor. Mostrar próxima ação autorizada e bloqueios no detalhe, com contrato/revisão/autor, pré-condições e handoff para operações ainda CLI.

**Aceite:** rascunho não oferece arquivar nem aprovar sem fluxo; proposta elegível indica aprovação humana; revisão histórica é somente leitura; confirmação não sobrevive a revisão concorrente; cenário de verificação sem evidência permanece bloqueado.

### GOV-03 — Desambiguar “pronta” e oferecer vista linear do Roadmap
**Categoria / alvo:** compreensão · Roadmap. **Prioridade / esforço:** P2 · M · E. **Dependências:** IA-03 para rótulos comuns; tratar rótulo primeiro.

**Problema e evidência:** E08 e `crates/kg-engine/src/changes.rs`: elegibilidade por dependências aceita rascunho, proposta e aprovada; a UI mostra “pronta”. **Impacto / causa:** ler como “autorizada para iniciar”. Timeline/detalhe mobilizam vários controles; a seleção móvel pode exigir nova ativação.

**Correção / arquivos:** `web/views/roadmap/{RoadmapView,Stage,Detail,Dock}.tsx`, `i18n.ts`. Mostrar prontidão das dependências separada de estado de aprovação; fornecer lista em ordem com link de detalhe visível e indicação ao revelar dependência filtrada. Não mudar regra de “ready” por causa do rótulo.

**Aceite:** rascunho sem dependências pode aparecer “Dependências atendidas” e “Rascunho”; aprovado bloqueado não se apresenta como iniciável; card/linha abre detalhe com controle visível em 390 px; preferência de movimento reduzido não depende de playback.

## Épico D — entrada, organização e padrões

### PRO-01 — Dar caminho acionável ao cadastro de projeto
**Categoria / alvo:** onboarding · Projetos. **Prioridade / esforço:** P1 · S para handoff / L para formulário · E. **Dependências:** requisito de autorização/raiz do backend antes do formulário.

**Problema e evidência:** E01: wizard concluído cai em catálogo vazio com `kg import data/<projeto>`; instalação sem dados novos não descobre `kg project create`. **Impacto / causa:** primeira jornada termina sem ação representada; `GET /api/projects` é o único endpoint do catálogo.

**Correção / arquivos:** `web/views/home/ProjectsView.tsx`, `i18n.ts`, `README.md`; se aprovada criação web, `crates/kg-server/src/routes/api.rs` com validação/escopo. CTA com instruções distintas para “Criar projeto” e “Importar existente”; evoluir para formulário apenas sob contrato explícito.

**Aceite:** catálogo vazio mostra ambas as opções e como atualizar/abrir; duplicidade e raiz inválida retornam mensagens acionáveis no canal disponível; teste com zero, um e dois projetos; download/cadastro nunca confundidos.

### SET-01 — Nomear etapas e manter revisão explícita no setup
**Categoria / alvo:** onboarding e administração · wizard. **Prioridade / esforço:** P2 · M · E. **Dependências:** preservar requisitos de `openspec/changes/setup-wizard`.

**Problema e evidência:** E01/E10: primeiro acesso mostra título de modelos antes de concluir Banco; catálogos podem estar em espera durante teste SQLite. **Impacto / causa:** dúvida se é preciso configurar todos os agentes para avançar; interface compartilhada com painel de perfis.

**Correção / arquivos:** `web/App.tsx`, `crates/kg-cli/src/wizard.rs`, `crates/kg-server/src/config_panel.rs` e estáticos do painel. Introduzir indicação de etapa/estado; conservar avisos de não migração, origem local, credenciais, aplicação e retomada.

**Aceite:** testar sucesso/erro SQLite, revisão antes de gravar, pular somente se contrato permitir, perfis pendentes impedem conclusão quando exigido, mudança de banco informa efeito, erro de inicialização oferece recuperação sem revelar segredo.

### IA-01 — Transformar Início em ponto de partida sem perder atividade
**Categoria / alvo:** arquitetura da informação · Início. **Prioridade / esforço:** P2 · S · Q. **Dependências:** nenhuma.

**Problema e evidência:** E01/E06: dashboard tem foco em escritas/KPIs e só Revisão/Abrir grafo; “nenhuma escrita” não indica ausência de conteúdo. **Impacto / causa:** visitante de projeto desconhecido precisa escolher sem orientação.

**Correção / arquivos:** `web/views/home/HomeView.tsx`, `styles/home.css`, `i18n.ts`. Dar atalhos Buscar/Explorar, retomar trilha se houver, resumo de saúde e feed curto com link ao Diário; deixar métricas existentes acessíveis.

**Aceite:** projeto vazio explica como adicionar; projeto com itens e sem eventos orienta Explorar; projeto com trilha oferece retomada; gráficos com alternativa tabular preservados.

### IA-02 — Explicitar cobertura do Diário e separar atividade de revisão
**Categoria / alvo:** informação · Atividade. **Prioridade / esforço:** P2 · M · E. **Dependências:** NAV-03 para links e NAV-01 para grupo final.

**Problema e evidência:** E04/C: `limit:500` por período e filtros cliente; a contagem pode aparentar representar todas as ocorrências. **Impacto / causa:** inferências indevidas sobre ausência de histórico; responsabilidade do endpoint e da paginação pouco visível.

**Correção / arquivos:** `web/views/Lists.tsx`, `api.ts`, `crates/kg-server/src/routes/api.rs` se houver paginação. Mostrar intervalo/limite e “X eventos no recorte carregado”; manter Diário leitura e Revisão fila com CTA; indicar vazio por filtro.

**Aceite:** com 501+ eventos, não afirmar total do período a partir de 500; limpar filtro retorna à coleção; datas e fuso legíveis; origem de Revisão volta com seleção/filtro preservados.

### IA-03 — Consolidar Trabalho e Biblioteca sem mover IDs
**Categoria / alvo:** IA transversal · menus e responsividade. **Prioridade / esforço:** P1 · L · E. **Dependências:** NAV-04, NAV-01.

**Problema e evidência:** E08/E09: Roadmap aparece primário e subnav; Specs dentro de Changes; Canvas tem galeria e catálogo lateral; tarefas de projeto e da Change compartilham nome. **Impacto / causa:** estruturas técnicas aparecem como pares sem relação de trabalho.

**Correção / arquivos:** `web/screens.tsx`, `components/Shell.tsx`, `views/changes/{Chrome,ChangesList,Specs}.tsx`, `views/{roadmap,tasks,canvas,graph}`. Trabalho reúne Tarefas/Changes/Specs/Roadmap; Biblioteca contém Canvas/trilhas; listas contextuais no Grafo só para o recorte. Manter links canônicos/aliases.

**Aceite:** cada destino canônico aparece em um grupo primário; Specs abre por Trabalho e link da Change, com mesma identidade; Roadmap tem contexto de Trabalho; Canvas vinculado ainda acessível no Grafo e leitor; não duplicar artefato ou contrato.

### CAN-01 — Mostrar contexto e revisão na passagem Grafo–Canvas
**Categoria / alvo:** continuidade · leitor/embutido/diff. **Prioridade / esforço:** P2 · M · E. **Dependências:** NAV-04.

**Problema e evidência:** E05/E07/C: o mesmo Canvas pode aparecer no Grafo, galeria, leitor e comparação; a volta e revisão dependem da entrada. **Impacto / causa:** confundir revisão histórica com a atual ou perder recorte de origem.

**Correção / arquivos:** `web/views/canvas/{index,CanvasReader,Embedded,Diff}.tsx`, `views/graph/Inspector.tsx`, `router.ts`. Sinalizar revisão aberta, link permanente, abrir leitor e voltar para origem válida com nó/recorte; manter foco de seção.

**Aceite:** abrir canvas vinculado a partir de nó, ir ao leitor e voltar com nó/filtros; abrir revisão antiga por link e comparar sem trocar silenciosamente para atual; entrada direta oferece voltar à Biblioteca; exportação identifica revisão/escopo.

### UI-01 — Consolidar tabs, folhas, modal e foco entre telas
**Categoria / alvo:** acessibilidade / consistência. **Prioridade / esforço:** P1 · M · E. **Dependências:** nenhuma; compartilhar contrato com NAV-04.

**Problema e evidência:** E07/E09/C: abas de navegação, filtros, modal de edição e folhas usam mecanismos diferentes; título do diálogo não dá nome acessível automaticamente. **Impacto / causa:** teclado e leitor de tela não encontram a mesma hierarquia/aplicam Voltar de forma distinta.

**Correção / arquivos:** `web/components/{ui,SyncCenter,Shell}.tsx`, `layers.ts`, `views/changes/Chrome.tsx`, `views/canvas/Diff.tsx`, `views/roadmap/Detail.tsx`. Separar Tabs ARIA de navegação, modal nomeado, foco inicial/restauração, heading principal e estados anunciados; preservar Escape/Back e não descartar rascunho.

**Aceite:** navegação de tabs com setas e associação painel/aba, diálogo com nome e sem fuga de Tab, Back/Escape retornam foco, Grafo e Roadmap vazio têm h1; teste manual teclado e leitores de tela em fluxos-chave.

### UI-02 — Padronizar vazios, carregamento, erro e data sem apagar conteúdo útil
**Categoria / alvo:** qualidade transversal · listas/detalhes. **Prioridade / esforço:** P2 · M · E. **Dependências:** SEA-01 define semanticamente dados antigos.

**Problema e evidência:** E03/E06/E08/C: busca duplica loading; mesma mensagem para filtro vazio e fila vazia; horários do feed usam `Z`, Diário/inspector usam local. **Impacto / causa:** difícil saber se ainda carrega, se falhou ou se há dados fora do filtro.

**Correção / arquivos:** `web/components/ui.tsx`, `i18n.ts`, `views/{Lists,home/HomeView,search/SearchView,roadmap/RoadmapView}.tsx`. Adotar variantes carregando/vazio inicial/sem correspondência/parcial/erro; uma região live por mudança, retry e limpar filtros; fuso visível e formatado de modo consistente.

**Aceite:** cobrir as variantes com fixture e erro simulado, sem mensagem duplicada nem esconder dados em segundo plano; hora local/fuso consistente no mesmo evento; foco e layout estáveis.

### UI-03 — Medir contraste, zoom, toque e reflow das superfícies críticas
**Categoria / alvo:** verificação de acessibilidade · temas e responsividade. **Prioridade / esforço:** P2 · M · V. **Dependências:** UI-01 para componentes alterados; medição inicial independente.

**Problema e evidência:** E09/H: rótulos cortam e menus mudam; na mudança Grafite → Papel houve diferença momentânea entre a troca do texto e a do fundo de alguns botões. Não há laudo de contraste estável nem validação em dispositivos físicos. **Impacto / causa provável:** risco de perda de função em zoom/tema/toque; transições CSS e breakpoints precisam ser medidos.

**Correção / arquivos:** `web/{themes.css,styles.css}`, `styles/{graph,search,roadmap}.css`, `components/ThemePicker.tsx`. Medir estados e ajustar só os tokens/controles que falharem; rodar em tema claro/escuro e movimento reduzido.

**Aceite:** relatório com contraste WCAG AA para texto/controles aplicáveis, inclusive uma verificação separada da transição de tema, reflow a 320 CSS px/zoom 200%, teclado visível, alvos confortáveis para toque e alternativas a arrasto; registrar exceções justificadas do palco bidimensional e resultado por tema.

### PERF-01 — Separar o custo do Grafo e do Canvas da primeira visita
**Categoria / alvo:** eficiência · build inicial. **Prioridade / esforço:** P2 · M · V. **Dependências:** medir antes; manter modelo de precache offline.

**Problema e evidência:** rodada anterior: entrada principal com ~409 kB gzip; `screens.tsx` importa telas pesadas de forma estática. **Impacto / causa provável:** custo inicial inclusive para Projetos/Busca; sem tempos medidos de usuário.

**Correção / arquivos:** `web/screens.tsx`, `App.tsx`, `sw.ts`, `apps/web/vite.config.ts`. Medir requisições/CPU sob perfis definidos, testar divisão por rota e fallback único, incluindo instalação fria e cache previamente baixado.

**Aceite:** na mesma fixture e build, entrada fria de Projetos não carrega motor do Grafo na primeira navegação; não aumentar erros ou espera perceptível de modo mensurado; navegação offline continua conforme o contrato e testes existentes.

### GRA-06 — Validar visões salvas antes de criar persistência compartilhada
**Categoria / alvo:** evolução · Grafo recorrente. **Prioridade / esforço:** P3 · S de pesquisa, M se aprovada · V. **Dependências:** GRA-03, NAV-04.

**Problema e evidência:** E05/C: URL já expressa recorte, mas não há coleção nomeada de vistas; frequência dessa necessidade não medida. **Impacto / causa provável:** repetição de filtros para investigações recorrentes.

**Correção / arquivos:** `web/views/graph/{state,commands}.ts`, `GraphView.tsx`. Primeiro testar comando “Copiar link desta visão” e hipótese de favoritos locais por projeto, sem criar entidade sincronizada por antecipação.

**Aceite:** recorte recarrega modo, filtros e seleção válidos; link não codifica credenciais nem preferências de outros projetos; só avançar para coleção se sessões de tarefa demonstrarem retorno a recortes com frequência.
