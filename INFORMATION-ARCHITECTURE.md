# Arquitetura da informação — Knowledge Base

[Diagnóstico e evidências](UX-AUDIT.md) · [Navegação](NAVIGATION-AUDIT.md) · [Backlog de implementação](ACTIONABLES.md)

## Sitemap atual

Rotas canônicas têm hash. Em `#/p/:projeto`, `home` é implícita; `:capacidade` pode ter vários segmentos e `:id` preserva a identidade publicada. Parâmetros sem URL explícita abaixo são estado local ou de camada, e não rotas separadas.

```text
Origem da instalação do KG
├── Bootstrap / sessão → wizard em iframe (/setup?auto=1), aviso remoto ou Login
├── #/ → Projetos
│   ├── Cartão → Início do projeto
│   ├── Disponibilizar / atualizar cópia offline
│   └── Trilhas publicadas → Grafo?t=<id>&passo=1
└── #/p/:projeto[/home] → Início (atividade, KPIs, revisão, grafo, últimos eventos)
    ├── graph → Grafo (painéis, inspeção e modos)
    ├── search → Busca de nós e canvases
    ├── tasks → Tarefas → tasks/:id
    ├── changes → Changes → changes/:id
    │   ├── specs → Specs vigentes → specs/:capacidade
    │   └── roadmap → Roadmap → detalhe inline/folha da Change
    ├── canvas → Galeria → canvas/:id → leitores, revisão/compare, coleções
    ├── pending → Revisão (suspeitos/vencidos) → Grafo
    ├── journal → Diário → destino de evento (atualmente Grafo genérico)
    └── config → Conectar ao painel local → configuração de harness

Outras superfícies
├── Painel de administração em origem loopback própria: perfis, wizard, prévia/aplicar/reverter
├── Ações na casca: trocar projeto, todos os projetos, tema, edição local, sair
├── /live/:projeto/* e /snapshot/:projeto/*: visualizador anterior, projeção viva/instantâneo
└── /api/* e exportação Markdown/estáticos: interfaces de integração, não destinos do menu
```

Fontes: `apps/web/src/App.tsx`, `apps/web/src/router.ts`, `apps/web/src/screens.tsx`, `apps/web/src/components/Shell.tsx`, `crates/kg-server/src/{lib,config_panel}.rs` e `crates/kg-server/src/routes/{api,data,live,sync}.rs`. Aliases diretos: `canvases→canvas`, `change→changes`, `inicio→home`, `grafo→graph`; hashes antigos de seleção, Canvas, trilha etc. passam pelo adaptador de `router.ts`.

**Canvases KG:** [mapa atual](http://127.0.0.1:7420/#/p/knowledge-base/canvas/kg-ux-sitemap-atual) · [mapa proposto](http://127.0.0.1:7420/#/p/knowledge-base/canvas/kg-ux-sitemap-proposto). Ambos vinculados ao dossiê `auditoria-ux-arquitetura-navegacao`; o visualizador requer o KG servindo esse projeto.

## Inventário de rotas, ações e estados

| Destino / contexto | Subnavegação e estado | Operação / vazio / falha |
| --- | --- | --- |
| Login / wizard local | Verificação de ambiente, autenticação, banco, perfis, revisão, aplicação e tentativa de retomar o app | Login e sair; teste de conexão sem migração; origem remota recebe instrução local; erros inline e espera de troca de banco |
| `#/` Projetos | Cartões, contadores, trilhas, raiz opcional | Abrir/baixar offline; vazio indica CLI; carregamento leve antes dos totais; falha de download por projeto |
| `home` | KPIs; atividade em 14 dias, rankings em 7; tabela dos gráficos; feed com links | Abrir grafo/revisão; projeto sem escritas mostra aviso e seções vazias |
| `graph` | `sel`, `modo`, direção/profundidade/tipos, `de`/`para`, `grupo`, recolhidos/expandidos, filtros de status/tipo/domínio/relação/tag/tarefa/proximidade/prazo/lente, `mud`, `layout`, `cor`, `c`, `t`, `passo`, `q`; ver `views/graph/state.ts` para defaults/aliases | Selecionar, copiar ID, focar, investigar, abrir fontes/Canvas, editar nó/aresta; progresso parcial e retry; seleção inválida, filtrada ou ausência de caminho são estados diferentes |
| `search` | `q`, `natureza`, `tipos`, `dominios`, `status`, `tarefa`; facetas em coluna ou folha; destaque, resultados, mais itens | Buscar/limpar/abrir no Grafo/Canvas; carregamento, parcial, limite, sem correspondência e falha (E03) |
| `tasks`, `tasks/:id` | `q`, `estado`; dossiê `secao`, conhecimento/Canvas/Specs/pendências/relações | Consulta, copiar relatório e links; faltam ações locais de criar/vincular/fechar; vazios da lista e de cada seção |
| `changes`, `changes/:id` | `q`, `estado`, `previa`; detalhe `rev`, `comparar`, `secao`; cabeçalho Changes/Specs/Roadmap; contrato, andamento, rastreabilidade, aprovação e verificação | Consultar, comparar e navegar; escrita pelo editor/CLI/MCP; ausência de Changes, revisão inexistente e diffs |
| `specs`, `specs/:capacidade` | `q`; `req` no detalhe, requisitos/cenários e histórico/Changes relacionadas | Leitura de capacidade vigente; inexistência/ausência de baseline; edição indireta por deltas |
| `roadmap` | `m`, `estado`, `prontas`; fases, timeline, dock, scrubber/playback e detalhe; navegação por dependência | Inspecionar fase, abrir Change ou dependência; sem Changes e sem seleção; filtros podem ocultar seleção |
| `canvas`, `canvas/:id` | Galeria `q`, `no`, `tag`; leitor `rev`, `diff`, `comparar`, seções/foco, revisão/histórico, fontes, roteiro e coleção profunda conforme documento | Ler, exportar, comparar, abrir nó e fontes; criação/edição pelo editor; estados sem Canvas, sem resultados, divergência e apoio suspeito |
| `pending` | `status`: todos, suspeitos, vencidos | Identificar divergência e seguir link; nenhuma revisão propriamente dita no fluxo web; vazio filtrado recebe o mesmo texto do vazio global |
| `journal` | `periodo`, `operacao`, `tarefa`; dias e links | Leitura limitada a 500 eventos, filtros locais; distinguir falta de eventos, falha e limite; não enviar toda natureza ao Grafo |
| `config` | `harness`, `t`/`u` de ligação (retirados da URL); estado separado por sessão do painel | Conectar/desconectar, catálogo, modelo/esforço, validar/salvar, prévia/aplicar/reverter; painel ausente, origem errada, perfil incompleto |
| Rota desconhecida | `#/p/:projeto/<desconhecida>` | Estado de rota inválida com link ao Início; não equivale a ID de entidade inexistente |

**Menus e camadas.** Desktop: header de projeto com seis destinos primários (Início/Grafo/Buscar/Tarefas/Changes/Roadmap), quatro adicionais (Canvas/Revisão/Diário/Configuração) e seletor, tema, Editar e Sair. Extras somem antes dos destinos principais; em largura intermediária rótulos viram ícones. Mobile: barra de seis destinos; em Grafo, troca Buscar/Roadmap por Explorar/Detalhes e, quando disponível, Canvas. Não existe sidebar global: a sidebar desktop do Grafo é de manipulação da visão. Ela reúne modos (mapa/foco/caminhos/impacto/domínio), Canvas/trilhas, estilos, filtros, legenda; palco tem controles, minimapa, menu do nó, atalhos, prévias e status; inspetor traz abas do nó, detalhes de arestas/grupos, Canvas/atividade conforme modo. No mobile há folhas Explorar, Detalhes e Canvas, prévia e menu por toque longo. Busca tem folha de filtros. Roadmap tem detalhe em painel/folha. Changes tem prévia inline e índices de leitura. Canvas tem índice/foco, comparação, exportação, fontes expansíveis e controles de roteiro. Casca também carrega seletor de temas e aviso de conectividade; editar abre `<dialog>` de rascunho/fila/conflitos. `ui.tsx`, `layers.ts`, `graph/{Sidebar,Header,Stage,Dialogs,Inspector,Mobile}.tsx`.

### Operações e relações

- **Nó e relação:** criação genérica; edição por inspetor ou editor; “Invalidar” marca obsoleto via backend, com semântica distinta de deletar. Relação aponta para origem/destino, fontes, tipo e proximidade. Nó aponta para relações, fontes, domínio/tags, Canvas e tarefa quando vinculada. Caminho e dependências são visualizações.
- **Domínio e agrupamento:** domínio tem operação administrativa no editor e filtro/modo no Grafo. Repo, tipo, tag, comunidades e hubs servem de faceta/agrupamento; não implicam subprojetos nem objeto administrável de grupo.
- **Canvas:** cria/edita/remove pelo editor genérico e CLI/MCP; galeria, leitor e grafo consultam; revisão, fontes, roteiro, exportar e comparação ficam na leitura. Canvas explica nós; trilha é um documento com passos que podem remeter a nós e canvases.
- **Tarefa:** criar/vincular/fechar no editor, consulta no dossiê; trabalho no projeto liga conhecimento, Canvas, Specs e relações. A tarefa interna de Change é etapa do contrato e tem estado/evidência de execução; não substituir uma pela outra.
- **Spec/Change:** Spec é baseline por capacidade e requisito. Change propõe deltas, gera apresentação, recebe revisão/aprovação, executa tarefas, verifica e arquiva. Roadmap lê Changes; Dossiê e Canvas explicam/evidenciam. O editor oferece Change/Spec via Change e workflow; cancelar preserva histórico; arquivar consolida Specs.
- **Operações restantes do editor:** métrica, medição, domínios, exportação de pendências, sincronizar e resolver alterações concorrentes. Extremos e tipos de aresta não são livremente trocados pelo formulário de edição. O backend estabelece revisão esperada, validação e regras de estado; desenho de UI não as substitui.

## Capacidades sem representação adequada

Inventário comparado com `crates/kg-cli/src/main.rs`, os comandos da CLI em `crates/kg-cli/src/commands/`, `crates/kg-mcp/src/tools/`, APIs de leitura em `routes/{api,data}.rs` e mutações em `routes/sync.rs`. “Sem interface adequada” não significa “sem implementação”.

| Capacidade | Hoje / lacuna | Lugar proposto |
| --- | --- | --- |
| Criar/registrar projeto, raiz, importar/exportar dados | CLI; catálogo HTTP de projetos é GET e cartão só abre/baixa; exportação de Canvas e da fila não são backup de projeto | Projetos > Administração: criar guiado ou instrução CLI fiel; importação/exportação continua operação avançada documentada |
| Saúde/integridade, órfãos/hubs, divergências de fonte, revalidação | Indicadores, fila e status são parciais; CLI/MCP `health`, `validate`, `verify-sources`, `revalidate` e manutenção têm semânticas próprias | Atividade > Revisão; Saúde como diagnóstico sob demanda. Revalidação exige fonte, resultado, autoria e proteção de revisão; não disparar manutenção global por abrir tela |
| Briefing, vizinhança, documentos, fontes | Paleta/Grafo e leitores exibem parte; CLI/MCP preparam contexto; API de vizinhos, documentos e fontes | Combinar contexto e seleção na exploração; não criar menu para cada ferramenta MCP |
| Domínios, métricas e medições | Gráfico e filtros consultam; editor genérico aceita operações; métricas/medição não têm ponto de entrada ligado à entidade | Organização em Explorar, medição no nó; administração de vocabulário no projeto |
| Aliases, sinônimos, mesclar/reclassificar, avaliações de utilidade | Busca usa aliases; CLI/MCP têm operações sem fluxo web equivalente | Detalhe/Organização avançada com prévia e destino preservado; avaliações opcionais, sem alterar validade automaticamente |
| Dossiê e fechamento de tarefa | Leitura e exportação Markdown; editor genérico tem criar/vincular/fechar; CLI/MCP podem consolidar evidências | Tarefas: entradas contextuais para ligar/fechar; preservar distinção entre fechamento simples e consolidação |
| Change: validação, simulação, conflitos, rebase, classificação, conformidade | Leitura parcial e workflow genérico; CLI/MCP cobrem ações adicionais | Detalhe da revisão, com ação indicada por estado e handoff para CLI quando necessário; aprovação humana explícita, nunca atalho de bypass |
| MCP/harness, instalação, diagnóstico, catálogo | `kg install`, `kg doctor`, `kg mcp`, painel local de perfis; no app a seção se parece com configuração de projeto | Instalação > Integrações e agentes; separar “configurar perfil”, “aplicar arquivos”, “registrar MCP” e “verificar conexão” |
| Extração, importação legada, manutenção automatizada | CLI/MCP técnicas; visualizador legado serve material importado | Documentação/diagnóstico de operador. Não promover para menu primário sem demanda comprovada |

## Sitemap proposto

```text
Instalação / dispositivo
├── Sessão · Aparência · Ajuda e atalhos
├── Administração local → Banco / Agentes e MCP / Diagnóstico
└── Projetos → criar ou registrar / abrir / uso offline
    └── Projeto ativo
        ├── Visão geral → Buscar, continuar trilha, ir à revisão
        ├── Explorar → Grafo | Biblioteca (Canvas e trilhas)
        │   ├── Recortes → Domínio / Repositório / Grupos derivados
        │   └── Detalhe contextual → Nó / Relação → fontes / Canvas
        ├── Trabalho → Tarefas | Changes | Specs vigentes | Roadmap
        │   ├── Tarefa → dossiê / vínculos / fechamento
        │   ├── Change → contrato / revisão / evidências / próximo passo
        │   └── Spec → capacidade / requisito / histórico
        ├── Atividade → Diário | A revisar
        └── Buscar no projeto (acesso persistente) → Nós | Canvas por faceta
```

**Desktop:** seletor persistente + Visão geral, Explorar, Trabalho, Atividade; Buscar separado como ação global *do projeto*. Opções internas aparecem abaixo do grupo; área de conta/instalação à parte; fila de sincronização perto do estado de conexão. **Mobile:** Início, Explorar, Buscar, Trabalho, Mais; Mais expõe Atividade e administração pertinente, com Revisão acessível também pelo resumo. Filtros/detalhes nunca substituem destinos. **Compatibilidade:** inicialmente só alterar composição e rótulos, preservar URLs existentes, IDs, hashes antigos, previews de revisão e links externos. Alteração de slug só com alias e testes (NAV-04).

**Por que agrupar:** Trabalho tem quatro representações úteis da entrega; não funde documento vigente, proposta e calendário num mesmo modelo. Atividade agrupa Diário e Revisão, mantendo diferença entre histórico e ação presente. Biblioteca administra descoberta de explicações; a lista de Canvas no Grafo passa a sugerir apenas os associados ao contexto, sem ser uma segunda galeria. Início permanece visão geral, com resumo do feed e atalhos, não substitui Diário. Configuração sai do conjunto *projeto*, preservando rota antiga e overrides. Remover apenas duplicação de entrada/controles, preservando funcionalidades.

### Regras de propriedade por contexto

- **Global da instalação:** escolher projetos, sessão, tema, acesso à ajuda, saúde do servidor e administração local. **Workspace físico:** raiz, arquivos e override de harness são contexto da máquina; não introduzir camada navegável “workspace” sem existir agrupador real de projetos.
- **Projeto:** fronteira de dado e sincronização; busca, permissões existentes, histórico, revisão, criação e catálogo. Nunca copiar estado específico de entidade para outro projeto. Repositório é faceta de proveniência; trate como recorte compartilhável, não nova fronteira.
- **Domínio:** classificação administrável; resumo/contagens e links para filtros. **Grupo/subgrupo:** cálculo visual, desdobrar/recolher; não criar CRUD sem modelo. **Nó e aresta:** inspecionar, copiar link, fontes, relações e edição compatível com escopo.
- **Canvas:** documento, revisões, evidências, exportação; **tarefa:** dossiê e vínculos; **Spec/Change:** baseline e decisão com revisão explícita. Cada um é dono de sua ação contextual, sem replicar seus controles completos na casca.
- **Ações de maior impacto:** revelar com rótulo específico depois de selecionar entidade/estado; prévia e confirmação proporcional; permissões, revisão esperada e decisão humana pertencem ao contrato existente, não à aparência do botão.
