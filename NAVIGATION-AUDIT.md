# Auditoria de navegação — Knowledge Base

[Evidências E01–E12](UX-AUDIT.md#método-e-força-da-evidência) · [Sitemap e contextos](INFORMATION-ARCHITECTURE.md) · [Acionáveis](ACTIONABLES.md)

## Mecanismos e problemas

| Mecanismo | Comportamento hoje | Contrato recomendado / item |
| --- | --- | --- |
| Header e marca | Marca abre Início do projeto ou catálogo; desktop tem menu longo e rótulos condicionais; abaixo de 768 px a navegação muda para barra | Uma seleção ativa por área sem depender de hover; preservar nomes de destinos a 768–1099 px; seletor de projetos com rótulo persistente. NAV-01/02 |
| Sidebar | Interna ao Grafo; mistura modos, Canvas/trilhas, visão, filtros e legenda | Opções que mudam o trabalho primeiro, ajustes de aparência depois; sidebar não substitui navegação do projeto. GRA-02 |
| Barra mobile e folhas | Barra tem destinos e ações; no Grafo muda composição; Detalhes abre folha; Back fecha no caso exercitado | Ordem e destinos estáveis entre telas; filtros/detalhes no escopo atual. Back/Escape fecha camada; teclado volta ao disparador quando existir. NAV-01/04, UI-01 |
| Breadcrumb / botão de retorno | Detalhes de Canvas, Change e outros têm navegação local própria; nó mostra “Posição no ecossistema”, não trilha da sessão. Casca volta ao topo ao trocar de rota | Breadcrumb expressa local (`Projeto › Trabalho › Changes › ID`) e ação “Voltar aos resultados”, se houver origem. Entrada direta sempre tem fallback canônico. NAV-04 |
| Seletor de projeto | Preserva `view`, descarta argumento e query; E02 confirmou busca em branco no destino. Links antigos sem projeto podem usar o último | Não transportar IDs entre projetos. Destino reutilizável mantém seção equivalente e indica a troca; reabrir A recupera apenas estado seguro de A ou usa seu Início. NAV-02 |
| Abas e índices | Mistura links para rota (Changes/Specs/Roadmap), Tabs internas, índice de seção e botões de filtro com `aria-pressed` | Links usam semântica de navegação e `aria-current`; abas reais ligam tab/tabpanel e setas; filtros são botões ou controles de formulário, com estado em URL quando compartilhável. UI-01 |
| Menu e atalhos do Grafo | `Ctrl+K` na tela, comandos por seletor, menu de nó e atalhos com o palco focado. Busca tem `/`, setas e Enter | Paleta do projeto com seção de destino e comandos seguros; atalhos de Grafo não interceptam digitação. Ajuda acessível fora de `?`. NAV-06 |
| Histórico e URL | `replaceState` padrão em filtros/entrada de texto, `push` em decisões explícitas selecionadas; histórico do inspetor separado; folha faz entrada transitória de histórico | Back cronológico, histórico de nó como ação separada e rotulada, filtros temporários não criam série de entradas; confirmar busca cria checkpoint após o debounce. SEA-02/NAV-04 |
| Links internos e entidades | Buscar, Canvas, Tarefas e feed já cruzam objetos; Diário usa `nodeHref` para qualquer evento. Roadmap pode limpar filtros ao revelar dependência | Resolver por entidade e relação sem reutilizar ID cego; indicar por que item está fora do filtro; oferecer voltar/limpar intencionalmente. NAV-03/GOV-03 |
| Voltar do Roadmap/Canvas | Roadmap seleciona via `replace`, mobile distingue selecionar e abrir detalhe; leitor de Canvas tem galeria e versão/compare | Abertura/ligações explícitas têm retorno previsível, sem esconder detalhe atrás de um segundo toque sem rótulo. Volta do leitor respeita origem válida. GOV-03/CAN-01 |

**Leitura do código:** `router.ts` e `layers.ts` distinguem parâmetros de URL, entrada de histórico de camada e estado visual. `Shell.tsx` demonstra o reset de rolagem/foco; `graph/Inspector.tsx` demonstra histórico de seleção; `SearchView.tsx` demonstra a disputa entre debounce/Enter; `roadmap/RoadmapView.tsx:79–164` distingue seleção, filtro e ativação da folha.

## Jornadas críticas: atual → ideal

Contagens são ações visíveis no caminho indicado, sem contar digitação/requisições. `N` navegador; `CLI` caminho executado só pela CLI; `C` fonte. O ideal é hipótese e critério de desenho, não resultado testado.

| Jornada | Caminho atual e fricção | Caminho ideal verificável |
| --- | --- | --- |
| Primeiro acesso | **N E01:** app → wizard embutido → teste SQLite → revisar → confirmar → Projetos sem registros. Título da área fala de modelos, estado vazio fala só de importação | Etapas nomeadas Banco/Agentes/Resumo conforme necessárias; da conclusão escolher cadastrar projeto/importar ou adiar orientação de agentes quando o contrato permite |
| Cadastrar projeto | **N/CLI E01:** catálogo não oferece cadastro; `kg project create` criou os dois projetos; atualizar catálogo abriu os cartões | 1 CTA no catálogo, formulário de criação com raiz opcional quando houver operação autorizada; alternativa CLI explícita no mesmo ponto, sem simular sucesso |
| Alternar projetos | **N E02:** uma seleção leva a `sul/search` sem consulta; conteúdo anterior não se confunde com o outro projeto | Uma seleção, com destino equivalente estável. Sem compartilhamento de busca ou entidade entre projetos, com restauração de estado seguro no retorno |
| Explorar um projeto desconhecido | **N E01/E05:** cartão → Início → Grafo (2 cliques); trilha também pode ser aberta do cartão (1), se existir. Métricas dominam antes da escolha de objetivo | Início oferece Buscar, Explorar e Continuar trilha de forma contextual; vazio explica como o primeiro conteúdo entra |
| Encontrar conhecimento | **N E02/E03:** Buscar → digitar → “Abrir no grafo”; Voltar recupera consulta dessa transição, mas consultas sucessivas confirmadas após debounce não formam histórico. Falha 503 associa resultado anterior ao termo novo | Abrir resultado/Canvas com identidade e estado; novo Enter forma checkpoint, voltar restabelece consulta/filtros; falha mantém resultado anterior identificado e Retry |
| Investigar dependências | **N E05:** nó → Detalhes/inspector → Dependências; direto/transitivo e caminho; aresta acessível por deep link; trilha exibiu passo 1/2 | Da seleção, uma ação com direção escrita; abrir nó/aresta mantém perspectiva e permite subir um nível sem reiniciar o mapa |
| Criar e editar conhecimento | **N E07:** no primeiro uso, quatro controles até salvar (Editar, baixar, Nova edição, Salvar; mais dados). Depois Editar nó → salvar. Nova edição pede ID e usa JSON para estruturas | Criar Nó/Relação no contexto com campos guiados; editor único, título de entidade e pré-condição de cache explicada; confirmar sincronização separada do salvamento local |
| Organizar conhecimento | **C/N E05/E07:** filtros/grupos e modo Domínio no Grafo; domínio persistente é operação no editor genérico. Grupo visual não é entidade CRUD | Filtros e expansão descobríveis com estado e contagens; edição de domínio/tag no contexto, com prévia de efeito e agrupamento mantido visual |
| Tratar suspeita | **N/C E06:** Revisão → suspeitos → nó/aresta; motivo técnico, sem decisão de revisão web. `kg revalidate … --result unchanged` executado na fixture | Abrir a evidência, escolher sem mudança/alterado/inválido conforme o contrato, revisar consequência e voltar à fila com filtro preservado |
| Criar e consultar Canvas | **N E07:** Editar → Nova edição → Entidade Canvas → dados + blocos JSON → salvar → abrir galeria/leitor. Leitor mostra apoio suspeito, fontes e histórico | Novo Canvas visível na Biblioteca ou a partir de nó; bloco simples guiado, edição DSL avançada; ações do leitor e volta à origem preservadas |
| Gerenciar tarefa | **N E07:** criar pelo seletor, abrir dossiê e retornar ao seletor para fechar. A entrada `tarefa-ui` aparece como `ui` após normalização; dossiê final mostrou `encerrada` | Criar da lista e abrir pelo ID canônico; ações Vincular/Fechar no dossiê, distintas de concluir tarefa executora; preservar operações avançadas CLI |
| Consultar Specs e Changes | **N E08:** Changes → detalhe/revisão; Specs por subnav (vazia na fixture); Roadmap abre por menu e pela subnav. Inconsistência entre `rascunho` e `pronta` merece isolamento | Trabalho expõe três perspectivas com mesmo contexto; próximo passo tem rótulo de estado/revisão; Spec vigente nunca se confunde com proposta. Detalhe de Spec com conteúdo segue como teste pendente |
| Configurar MCP e agentes | **N/C E10:** rota Configuração abre instruções; o painel loopback listado recebeu sessão e exibiu harnesses. Validação vazia do perfil OpenCode informou a ausência de campos. Aplicar perfis e registrar/diagnosticar MCP são operações distintas | Menu Administração local nomeia host e override; acessar painel local com recuperação documentada, guiar prévia/aplicação e mostrar diagnóstico de registro/conexão sem prometer acesso ao modelo |

## Matriz de ações

| Classe | Onde aparece | Exemplos e regra |
| --- | --- | --- |
| Global da instalação | Header/conta | Projetos, Aparência, Ajuda, Sair. Agrupar utilitários, sem misturar com invalidar dado de projeto |
| Global do projeto | Visão geral/header persistente | Buscar, criar por tipo, fila de sincronização. Criação entra no editor com escopo ativo; a fila não precisa disputar o mesmo botão |
| Primária contextual | Título da entidade ou vista | Explorar vizinhança, abrir fonte, revisar pendência, novo Canvas, abrir Change. Uma prioridade visível por estado |
| Secundária contextual | Ações próximas ou menu “Mais” do objeto | Copiar ID/link, exportar, comparar revisão, ajustar apresentação, abrir pasta/arquivo quando disponível |
| Administrativa | Projetos, Organização ou Administração local | Cadastrar/importar, vocabulário, perfis, banco, MCP. Superfície identifica máquina/projeto, acesso e revisão prévia |
| Destrutiva/unidirecional | Zona separada de ação contextual | Invalidar nó/relação, remover Canvas, fechar tarefa, cancelar Change, apagar rascunho, arquivar consolidando Specs. Confirmar alvo/efeito, não usar “Salvar” como ação final; preservar regras e confirmações do backend |

## Critérios transversais de navegação

1. Entrada direta, reload, Voltar e Avançar cobrem nó, relação, Canvas com revisão/seção, tarefa com seção, Spec com requisito e Change com revisão/compare. Links do visualizador antigo chegam à mesma entidade.
2. Guardar na URL o que define o conteúdo compartilhado; salvar por projeto no navegador apenas preferências úteis; não colocar segredos ou rascunho na URL. Tooltips/hover e abertura temporária de folhas não são URLs públicas.
3. Folha/modal usa uma camada de histórico; Back dentro dela não abandona o projeto. Back de detalhe para lista restaura filtros e, quando útil, rolagem/foco; breadcrumbs não inventam origem. Sidebar de Grafo e histórico interno se mantêm distintos.
4. Links mostram título humano com metadado e estado, codificam ID (incluindo `|` em relação e `/` em capacidade), e distinguem removido, sem permissão, origem indisponível e nunca encontrado. Não resolver entidade por ID sem o projeto e a natureza.
5. Caminho por teclado e toque não exige hover/long press. Ações investigativas e administrativas mostram o escopo antes de executar; um resultado por intenção, sem duplicar menus para facilitar só um dispositivo.
