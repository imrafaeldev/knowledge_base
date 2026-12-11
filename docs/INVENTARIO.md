# Inventário do port

O backlog do port, uma linha por ação: ferramenta MCP, comando de CLI, ação de tela e rota HTTP. As regras de trabalho estão em [DIRETRIZES.md](DIRETRIZES.md).

- **Levantamento:** 2026-12-09, feito lendo o código, sem executar nada. Referência: `/home/rafael/kg`, incluindo as alterações não commitadas do viewer. Port: `rewrite/rust-port`.
- **Estados:**
  - `ok`: existe e está ligado de ponta a ponta;
  - `parcial`: existe, mas falta algo, descrito na linha;
  - `falta`: não existe.
- **Manutenção:** quem concluir uma ação atualiza a linha dela e o resumo abaixo no mesmo commit.

## Resumo

| Frente | Ações | ok | parcial | falta |
|---|---|---|---|---|
| MCP | 106 | 104 | 0 | 2 |
| CLI | 127 | 114 | 0 | 13 |
| UI: telas | 227 | 216 | 10 | 1 |
| UI: rotas HTTP | 36 | 36 | 0 | 0 |
| Desktop e site estático | 8 | 2 | 4 | 2 |
| **Total** | **504** | **472 (94%)** | **14** | **18** |

Se cada parcial contar como meia ação, o port está em cerca de **95%**.

## MCP

Resumo: 106 ações, 104 ok, 0 parcial, 2 falta.

### Grafo — leitura

| Ação | Python | Rust | Estado | O que falta |
|---|---|---|---|---|
| Busca unificada em nós e canvases | `kg_buscar` (mcp.py) | `kg_search` (tools/read.rs) | ok |  |
| Briefing para começar a tarefa | `kg_contexto` (mcp.py) | `kg_context` (tools/read.rs) | ok |  |
| O que o grafo sabe de um arquivo | `kg_sobre_arquivo` (mcp.py) | `kg_about_file` (tools/read.rs) | ok |  |
| Mostrar nó ou aresta completo | `kg_mostrar` (mcp.py) | `kg_show` (tools/read.rs) | ok |  |
| Vizinhança até 3 saltos | `kg_vizinhos` (mcp.py) | `kg_neighbors` (tools/read.rs) | ok |  |
| Fila de revisão priorizada | `kg_pendentes` (mcp.py) | `kg_pending` (tools/read.rs) | ok |  |
| Relatório de saúde do grafo | `kg_saude` (mcp.py) | `kg_health` (tools/read.rs) | ok |  |
| Auditoria de uma sessão | `kg_sessao` (mcp.py) | `kg_session` (tools/read.rs) | ok |  |
| O que mudou num período (diário) | `kg_mudancas` (mcp.py) | `kg_changes` (tools/read.rs) | ok |  |
| Séries de medições por métrica | `kg_medicoes` (mcp.py) | `kg_measurements` (tools/read.rs) | ok |  |
| Listar projetos e o padrão da sessão | `kg_projetos` (mcp.py) | `kg_projects` (tools/read.rs) | ok |  |

### Grafo — escrita

| Ação | Python | Rust | Estado | O que falta |
|---|---|---|---|---|
| Criar nó | `kg_adicionar_no` (mcp.py) | `kg_add_node` (tools/write.rs) | ok |  |
| Atualizar nó | `kg_atualizar_no` (mcp.py) | `kg_update_node` (tools/write.rs) | ok |  |
| Criar ou atualizar aresta | `kg_ligar` (mcp.py) | `kg_link` (tools/write.rs) | ok |  |
| Trocar o tipo de uma aresta | `kg_retipar` (mcp.py) | `kg_retype` (tools/maintenance.rs) | ok |  |
| Registrar revalidação | `kg_revalidar` (mcp.py) | `kg_revalidate` (tools/write.rs) | ok |  |
| Fundir nó duplicado | `kg_fundir` (mcp.py) | `kg_merge` (tools/maintenance.rs) | ok |  |
| Lote atômico de escritas | `kg_registrar` (mcp.py) | `kg_record` (tools/write.rs) | ok |  |
| Declarar sessão sem nada a registrar | `kg_nada_a_registrar` (mcp.py) | `kg_nothing_to_record` (tools/write.rs) | ok |  |
| Catálogo de métricas (listar, adicionar) | `kg_metricas` (mcp.py) | `kg_metrics` (tools/write.rs) | ok |  |
| Registrar medição num nó | `kg_medir` (mcp.py) | `kg_measure` (tools/write.rs) | ok |  |

### Manutenção e curadoria

| Ação | Python | Rust | Estado | O que falta |
|---|---|---|---|---|
| Manutenção mecânica do grafo | `kg_manutencao` (mcp.py) | `kg_maintenance` (tools/maintenance.rs) | ok |  |
| Sinônimos de busca (listar, adicionar, remover) | `kg_sinonimos` (mcp.py) | `kg_synonyms` (tools/maintenance.rs) | ok |  |

### Extração

| Ação | Python | Rust | Estado | O que falta |
|---|---|---|---|---|
| Extrair endpoints, tabelas e eventos do código | `kg_extrair` (mcp.py) | `kg_extract` (tools/extract.rs) | ok | `Kg::extract(project, repos, simulate, meta)` lê `extraction` do schema (subchaves legadas em português, com apelidos em inglês), grava nós, ligações e estado numa transação e, sem mudança no código, não grava nada |

### Uso

| Ação | Python | Rust | Estado | O que falta |
|---|---|---|---|---|
| Avaliar utilidade de um item (util, inutil, enganoso) | `kg_util` (mcp.py) | `kg_useful` (tools/usage.rs) | ok |  |

### Tarefas

| Ação | Python | Rust | Estado | O que falta |
|---|---|---|---|---|
| Dossiê da tarefa | `kg_tarefa_dossie` (mcp.py) | `kg_task_dossier` (tools/tasks.rs) | ok |  |
| Vincular nós, canvases e specs à tarefa | `kg_tarefa_vincular` (mcp.py) | `kg_task_link` (tools/tasks.rs) | ok |  |
| Relatório Markdown da tarefa | `kg_tarefa_relatorio` (mcp.py) | `kg_task_report` (tools/tasks.rs) | ok |  |
| Encerrar a tarefa com sínteses | `kg_tarefa_encerrar` (mcp.py) | `kg_task_close` (tools/tasks.rs) | ok |  |

### Canvas

| Ação | Python | Rust | Estado | O que falta |
|---|---|---|---|---|
| Criar canvas | `canvas_criar` (mcp.py) | `canvas_create` (tools/canvas.rs) | ok |  |
| Ler canvas | `canvas_obter` (mcp.py) | `canvas_get` (tools/canvas.rs) | ok |  |
| Atualizar canvas por patch | `canvas_atualizar` (mcp.py) | `canvas_update` (tools/canvas.rs) | ok |  |
| Listar canvases | `canvas_listar` (mcp.py) | `canvas_list` (tools/canvas.rs) | ok |  |
| Buscar nos canvases | `canvas_buscar` (mcp.py) | `canvas_search` (tools/canvas.rs) | ok |  |
| Diff entre revisões do canvas | `canvas_diff` (mcp.py) | `canvas_diff` (tools/canvas.rs) | ok |  |
| Remover canvas | `canvas_remover` (mcp.py) | `canvas_remove` (tools/canvas.rs) | ok |  |
| Validar documento sem gravar | `canvas_validar` (mcp.py) | `canvas_validate` (tools/canvas.rs) | ok |  |
| Gerar blocos DSL | `canvas_gerar` (mcp.py) | `canvas_generate` (tools/canvas.rs) | ok |  |
| Andamento de coleção deep | `canvas_deep` (mcp.py) | `canvas_deep` (tools/canvas.rs) | ok |  |
| Exportar canvas ou seção em Markdown | `canvas_exportar` (mcp.py) | `canvas_export` (tools/canvas.rs) | ok |  |
| URL do canvas no visualizador | `canvas_abrir` (mcp.py) | `canvas_open` (tools/canvas.rs) | ok |  |

### Specs

| Ação | Python | Rust | Estado | O que falta |
|---|---|---|---|---|
| Listar specs vigentes | `kg_spec_listar` (normas/mcp.py) | `kg_spec_list` (tools/norms.rs) | ok |  |
| Ler spec ou requisito | `kg_spec_obter` (normas/mcp.py) | `kg_spec_get` (tools/norms.rs) | ok |  |
| Divergências entre specs e fontes | `kg_drift` (normas/mcp.py) | `kg_drift` (tools/norms.rs) | ok |  |

### Changes

| Ação | Python | Rust | Estado | O que falta |
|---|---|---|---|---|
| Listar Changes | `kg_change_listar` (normas/mcp.py) | `kg_change_list` (tools/norms.rs) | ok |  |
| Ler Change (inteira, seções, itens) | `kg_change_obter` (normas/mcp.py) | `kg_change_get` (tools/norms.rs) | ok |  |
| Criar Change | `kg_change_criar` (normas/mcp.py) | `kg_change_create` (tools/norms.rs) | ok |  |
| Publicar nova revisão do contrato | `kg_change_revisar` (normas/mcp.py) | `kg_change_revise` (tools/norms.rs) | ok |  |
| Canvas publicado da Change | `kg_change_canvas` (normas/mcp.py) | `kg_change_canvas` (tools/norms.rs) | ok |  |
| Publicar apresentação (canvas/narrativa) | `kg_change_publicar_canvas` (normas/mcp.py) | `kg_change_publish_canvas` (tools/norms.rs) | ok |  |
| Diff semântico entre revisões | `kg_change_diff` (normas/mcp.py) | `kg_change_diff` (tools/norms.rs) | ok |  |
| O que falta para propor ou aprovar | `kg_change_validar` (normas/mcp.py) | `kg_change_validate` (tools/norms.rs) | ok |  |
| Simular o arquivamento | `kg_change_simular` (normas/mcp.py) | `kg_change_simulate` (tools/norms.rs) | ok |  |
| Impacto da revisão | `kg_change_impacto` (normas/mcp.py) | `kg_change_impact` (tools/norms.rs) | ok |  |
| Conflitos com baseline e entre Changes | `kg_change_conflitos` (normas/mcp.py) | `kg_change_conflicts` (tools/norms.rs) | ok |  |
| Resolver conflito entre Changes | `kg_change_resolver` (normas/mcp.py) | `kg_change_resolve` (tools/norms.rs) | ok |  |
| Rebase explícito | `kg_change_rebase` (normas/mcp.py) | `kg_change_rebase` (tools/norms.rs) | ok |  |
| Propor | `kg_change_propor` (normas/mcp.py) | `kg_change_propose` (tools/norms.rs) | ok |  |
| Aprovar (humano) | `kg_change_aprovar` (normas/mcp.py) | `kg_change_approve` (tools/norms.rs) | ok |  |
| Iniciar implementação | `kg_change_iniciar` (normas/mcp.py) | `kg_change_start` (tools/norms.rs) | ok |  |
| Progresso de tarefa | `kg_change_tarefa` (normas/mcp.py) | `kg_change_task` (tools/norms.rs) | ok |  |
| Definir fase da Change | `kg_change_fase` (normas/mcp.py) | `kg_change_phase` (tools/norms.rs) | ok |  |
| Reclassificar nível de tarefa | `kg_change_classificar` (normas/mcp.py) | `kg_change_classify` (tools/norms.rs) | ok |  |
| Registrar evidência de cenário | `kg_change_evidencia` (normas/mcp.py) | `kg_change_evidence` (tools/norms.rs) | ok |  |
| Matriz de conformidade | `kg_change_conformidade` (normas/mcp.py) | `kg_change_conformance` (tools/norms.rs) | ok |  |
| Verificar | `kg_change_verificar` (normas/mcp.py) | `kg_change_verify` (tools/norms.rs) | ok |  |
| Arquivar | `kg_change_arquivar` (normas/mcp.py) | `kg_change_archive` (tools/norms.rs) | ok |  |
| Cancelar | `kg_change_cancelar` (normas/mcp.py) | `kg_change_cancel` (tools/norms.rs) | ok |  |
| URL da Change no visualizador | `kg_change_abrir` (normas/mcp.py) | `kg_change_open` (tools/viewer.rs) | ok | `Kg::open_change` valida a Change e garante o visualizador servindo |

### Orquestração

| Ação | Python | Rust | Estado | O que falta |
|---|---|---|---|---|
| Tarefas prontas para delegar | `kg_orquestrar_plano` (normas/mcp.py) | `kg_orchestrate_plan` (tools/orchestration.rs) | ok |  |
| Abrir lease e despachar tarefa | `kg_orquestrar_despachar` (normas/mcp.py) | `kg_orchestrate_dispatch` (tools/orchestration.rs) | ok |  |
| Fim de uma tentativa | `kg_orquestrar_resultado` (normas/mcp.py) | `kg_orchestrate_result` (tools/orchestration.rs) | ok |  |
| Retomar despachos vencidos | `kg_orquestrar_retomar` (normas/mcp.py) | `kg_orchestrate_resume` (tools/orchestration.rs) | ok |  |
| Reconciliar despacho interrompido | `kg_orquestrar_reconciliar` (normas/mcp.py) | `kg_orchestrate_reconcile` (tools/orchestration.rs) | ok |  |

### Configuração

| Ação | Python | Rust | Estado | O que falta |
|---|---|---|---|---|
| Abrir painel local de modelos e esforços | `kg_config_abrir` (normas/mcp.py) | `kg_config_open` (tools/config.rs) | ok | `Kg::config_open` reaproveita o painel que responde ou inicia o executável com `kg config panel`, que agora existe |
| Mostrar perfis por harness e situação | `kg_config_mostrar` (normas/mcp.py) | `kg_config_show` (tools/config.rs) | ok | `Kg::config_show(project, harness)` |

### OpenSpec

| Ação | Python | Rust | Estado | O que falta |
|---|---|---|---|---|
| Importar o OpenSpec (simulação ou aplicação) | `kg_migrar_openspec` (normas/mcp.py) | — | falta | não existe (`kg_migrate_openspec` em `PLANNED_TOOLS`); o importador do Python (`normas/importacao.py`, ~765 linhas, com conferência e reversão) não tem engine no Rust |
| Gates da fase 0 e autoridade normativa | `kg_migrar_situacao` (normas/mcp.py) | — | falta | não existe (`kg_migrate_status` em `PLANNED_TOOLS`) |

### Resources

| Ação | Python | Rust | Estado | O que falta |
|---|---|---|---|---|
| Listar resources (nós e canvases, paginado) | `resources/list` (mcp_recursos.py) | `resources/list` (resources.rs) | ok |  |
| Modelos de URI | `resources/templates/list` (mcp_recursos.py) | `resources/templates/list` (resources.rs) | ok |  |
| Ler nó (`kg://<projeto>/no/<id>`) | `resources/read` (mcp_recursos.py) | `resources/read` (resources.rs) | ok |  |
| Ler aresta (`.../aresta/<id>`) | `resources/read` (mcp_recursos.py) | `resources/read` (resources.rs) | ok |  |
| Ler canvas (`.../canvas/<id>`) | `resources/read` (mcp_recursos.py) | `resources/read` (resources.rs) | ok |  |
| Ler seção de canvas (`.../canvas/<id>/secao/<s>`) | `resources/read` (mcp_recursos.py) | `resources/read` (resources.rs) | ok |  |
| Ler saúde (`.../saude`) | `resources/read` (mcp_recursos.py) | `resources/read` (resources.rs) | ok |  |

### Prompts

| Ação | Python | Rust | Estado | O que falta |
|---|---|---|---|---|
| Listar prompts | `prompts/list` (mcp_prompts.py) | `prompts/list` (prompts.rs) | ok |  |
| Contexto da tarefa (com avisos de vencidos e suspeitos) | `kg-comecar` (mcp_prompts.py) | `kg-comecar` (prompts.rs) | ok |  |
| Gravar o que a tarefa descobriu | `kg-registrar` (mcp_prompts.py) | `kg-registrar` (prompts.rs) | ok |  |
| Explicar o assunto como canvas | `kg-explicar` (mcp_prompts.py) | `kg-explicar` (prompts.rs) | ok |  |
| Revisar se o canvas continua verdadeiro | `kg-revisar-canvas` (mcp_prompts.py) | `kg-revisar-canvas` (prompts.rs) | ok |  |
| Fluxos explore, propose, apply, verify, archive | `kg-explore` e outros 4 (mcp_prompts.py) | `kg-explore` e outros 4 (prompts.rs) | ok |  |

### Assinaturas

| Ação | Python | Rust | Estado | O que falta |
|---|---|---|---|---|
| Assinar resource (limite de 100) | `resources/subscribe` (mcp.py) | `resources/subscribe` (resources.rs) | ok |  |
| Cancelar assinatura | `resources/unsubscribe` (mcp.py) | `resources/unsubscribe` (resources.rs) | ok |  |
| Notificar mudança do resource assinado, inclusive escrita de outro processo | `notifications/resources/updated` (mcp.py) | `notifications/resources/updated` (resources.rs) | ok |  |
| Notificar mudança no conjunto de nós e canvases | `notifications/resources/list_changed` (mcp.py) | `notifications/resources/list_changed` (resources.rs) | ok |  |
| Observador ligado só enquanto há assinaturas | `_observar` (mcp.py) | `Hub::observe` (resources.rs) | ok |  |

### Servidor

| Ação | Python | Rust | Estado | O que falta |
|---|---|---|---|---|
| Handshake, negociação de protocolo e capacidades | `initialize` (mcp.py) | `initialize` (lib.rs) | ok |  |
| Lote JSON-RPC, erros e `ping` | `responder`/`servir` (mcp.py) | `handle`/`answer_line` (lib.rs) | ok |  |
| Instruções do servidor | `INSTRUCOES` (mcp.py) | `INSTRUCTIONS` (lib.rs) | ok |  |
| Argumento `projeto` em toda ferramenta (menos a que lista) | `_schema_com_projeto` (mcp.py) | `tool()` (lib.rs) | ok | chama-se `project` no Rust |

### Apelidos

| Ação | Python | Rust | Estado | O que falta |
|---|---|---|---|---|
| Nomes de ferramentas em português (`kg_contexto`, `canvas_gerar`, `kg_orquestrar_plano`...) | nomes atuais (mcp.py) | — | ok | em `crates/kg-mcp/src/compat.rs`; não aparecem em `tools/list` |
| Argumentos em português (`projeto`, `por`, `tarefa`, `segredo_confirmado`, `fontes`, `consulta`...) | argumentos atuais (mcp.py) | — | ok | traduzidos antes da desserialização (`compat.rs`) |
| Seções e itens de `kg_change_obter` em português (`secao`, `secoes`, `itens`) | `kg_change_obter` (normas/mcp.py) | `kg_change_get` (tools/norms.rs) | ok |  |
| Palavras antigas nas URIs (`no`, `aresta`, `secao`, `saude`) | `mcp_recursos.py` | `parse` (resources.rs) | ok |  |
| Argumentos em português de `canvas_gerar` (`nos`, `profundidade`, `colunas`...) | `canvas_gerar` (mcp.py) | `canvas_generate` (tools/canvas.rs) | ok | o engine traduz os nomes em inglês para os antigos |
| Lista `PLANNED_TOOLS` da skill | — | `PLANNED_TOOLS` (kg-cli/src/install.rs) | ok | lista os 2 nomes ainda inexistentes (`kg_migrate_openspec`, `kg_migrate_status`); remover cada um ao implementar |

Extras só no Rust, fora da contagem: `kg_stats`, `kg_journal`, `kg_tasks` (tools/read.rs e tools/tasks.rs), e `revision` em `canvas_get`.

## CLI

Resumo: 127 ações, 114 ok, 0 parcial, 13 falta.

### Projeto e dados

| Ação | Python | Rust | Estado | O que falta |
|---|---|---|---|---|
| Listar projetos | `kg projetos` (kg.py) | `kg project list` (commands/project.rs) | ok | |
| Criar projeto, com raiz opcional | `kg projetos criar <nome> [--raiz]` (kg.py) | `kg project create <nome> [--root]` (commands/project.rs) | ok | |
| Registrar a raiz das fontes do projeto | `kg projetos raiz <nome> <dir>` (kg.py) | `kg project set-root <nome> [raiz]` (commands/project.rs) | ok | |

### Consulta

| Ação | Python | Rust | Estado | O que falta |
|---|---|---|---|---|
| Busca unificada em nós e canvases | `kg buscar` (kg.py) | `kg search <termos…> [--type] [--tag] [--task] [--repo] [--domain] [--status] [--include-obsolete] [--nature] [--by] [--mode] [--fields] [--format] [--max-chars] [--limit] [--cursor]` (commands/query.rs) | ok | `Kg::read_search`: o mesmo caminho do MCP; apelidos em português ocultos. |
| Mostrar nó ou aresta completo, com relações | `kg mostrar` (kg.py) | `kg show <id> [--fields] [--format] [--max-chars] [--if-none-match]` (commands/query.rs; apelido `mostrar`) | ok | `Kg::read_item` (nó ou aresta `a|tipo|b`, com `etag`). |
| Navegar pela vizinhança de um nó | `kg vizinhos` (kg.py) | `kg neighbors <id> [--depth] [--relation] [--min-proximity] [--include-obsolete] [--fields] [--format] [--limit] [--cursor]` (commands/query.rs; apelido `vizinhos`) | ok | `Kg::read_neighbors`. |
| Briefing da tarefa em uma chamada | `kg contexto` (kg.py) | `kg context [termos…] [--query] [--file] [--task] [--budget]` (commands/query.rs; apelido `contexto`) | ok | `Kg::read_context`. |
| Fila de revisão priorizada | `kg pendentes` (kg.py) | `kg pending [--window-days] [--type] [--tag] [--task] [--repo] [--domain] [--by] [--fields] [--format] [--max-chars] [--limit] [--cursor]` (commands/query.rs) | ok | `Kg::read_pending`. |
| Camada semântica: aquecer cache e mostrar situação | `kg semantica aquecer\|situacao` (kg.py) | `kg semantics <projeto> warm\|status` (commands/query.rs) | ok | |
| Relatório de saúde do grafo | `kg saude` (kg.py) | `kg health` (commands/query.rs; apelido `saude`) | ok | `Kg::health`. |
| Validar a integridade (sai com 1 em erro) | `kg validar` (kg.py) | `kg validate` (commands/query.rs; apelido `validar`) | ok | `Kg::validate` (novo): `{valid, errors, warnings}`; sai com 1 em erro. |
| Avaliar a utilidade de um item (util, inutil, enganoso) | `kg util` (kg.py) | `kg useful <id> <rating> --reason [--by] [--session]` (commands/query.rs; apelido `util`, avaliações `util|inutil|enganoso`) | ok | `Kg::rate_item`. |
| Auditoria do que uma sessão escreveu | `kg sessao <id>` (kg.py) | `kg session [id]` (commands/query.rs; apelido `sessao`) | ok | `Kg::session_audit`; sem id, usa `KG_SESSION`. |
| O que mudou num período (diário de escritas) | `kg mudancas` (kg.py) | `kg changes [--since] [--until] [--domain] [--task] [--by] [--nature] [--operation]` (commands/query.rs; apelido `mudancas`) | ok | `Kg::changes_summary`, com `period_bound`. |
| Séries de medições por métrica | `kg medicoes <metrica>` (kg.py) | `kg measurements <metric> [--target] [--environment] [--condition] [--task] [--since] [--until] [--include-obsolete]` (commands/query.rs; apelido `medicoes`) | ok | `Kg::measurements`. |
| Conhecimento que cita um arquivo | `kg sobre <caminho> [--linhas]` (kg.py) | `kg about <caminho> [--lines]` (commands/hooks.rs; apelidos `sobre`, `--linhas`) | ok | |

### Escrita no grafo

| Ação | Python | Rust | Estado | O que falta |
|---|---|---|---|---|
| Criar nó | `kg adicionar-no` (kg.py) | `kg add-node [--type] [--id] [--title] [--summary] [--details|--details-file] [--tag] [--alias] [--domain|--no-domain] [--source] [--distinct-from] [--from-json]` (commands/graph.rs; apelido `adicionar-no`) | ok | `Kg::add_node_with_report`; autoria por `--by` (apelido `--por`) ou `KG_AGENT`. |
| Atualizar nó | `kg atualizar-no` (kg.py) | `kg update-node <id> [--title] [--summary] [--details] [--tag] [--remove-tag] [--source] [--remove-source] [--domain|--no-domain] [--alias] [--remove-alias] [--distinct-from] [--from-json]` (commands/graph.rs; apelido `atualizar-no`) | ok | `Kg::update_node`. |
| Criar ou atualizar aresta descrita | `kg ligar` (kg.py) | `kg link <de> <tipo> <para> --description [--proximity] [--source]` (commands/graph.rs; apelido `ligar`) | ok | `Kg::link`. |
| Trocar o tipo de uma aresta | `kg retipar` (kg.py) | `kg retype <id> --type` (commands/graph.rs; apelido `retipar`) | ok | `Kg::retype`. |
| Registrar revalidação | `kg revalidar` (kg.py) | `kg revalidate <id> --result unchanged|changed|invalid` (commands/graph.rs; apelido `revalidar`) | ok | `Kg::revalidate`; aceita `inalterado|alterado|invalido`. |
| Lote atômico de escritas | `kg registrar --de-json [--simular]` (kg.py) | `kg record --from-json [--dry-run]` (commands/graph.rs; apelido `registrar`) | ok | `Kg::record`; erros do lote saem em `{errors}` com código 1. |
| Fundir nó duplicado em outro | `kg fundir <manter> <absorver>` (kg.py) | `kg merge <manter> <absorver>` (commands/graph.rs; apelido `fundir`) | ok | `Kg::merge`. |
| Sinônimos do projeto (listar, adicionar, remover) | `kg sinonimos` (kg.py) | `kg synonyms list|add|remove [termos…]` (commands/graph.rs; apelido `sinonimos`) | ok | `Kg::synonyms`. |
| Registrar medição num nó | `kg medir` (kg.py) | `kg measure <nó> --metric --value --at --environment --source [--target] [--unit] [--condition]` (commands/graph.rs; apelido `medir`) | ok | `Kg::measure`. |
| Listar o catálogo de métricas | `kg metricas listar` (kg.py) | `kg metrics list` (commands/graph.rs; apelido `metricas listar`) | ok | `Kg::metrics`. |
| Declarar métrica no catálogo | `kg metricas adicionar` (kg.py) | `kg metrics add <id> --name --unit --direction` (commands/graph.rs; apelido `metricas adicionar`) | ok | `Kg::add_metric`; aceita `menor-melhor|maior-melhor`. |

### Manutenção e extração

| Ação | Python | Rust | Estado | O que falta |
|---|---|---|---|---|
| Marcar suspeito o que tem fonte alterada | `kg verificar-fontes` (kg.py) | `kg verify-sources` (commands/maintenance.rs; apelido `verificar-fontes`) | ok | `Kg::maintenance` (confere as fontes e propaga a suspeita). |
| Manutenção: vencidos, fontes e validação (com `--duplicatas`) | `kg manutencao` (kg.py) | `kg maintenance [--duplicates] [--threshold] [--dry-run]` (commands/maintenance.rs; apelido `manutencao`) | ok | `Kg::maintenance`, `duplicate_pairs_at` e `canvas_verify`; sai com 1 em erro de validação. |
| Inferir domínio dos nós sem domínio | `kg manutencao --inferir-dominios` (kg.py) | `kg maintenance --infer-domains [--dry-run]` (commands/maintenance.rs) | ok | `Kg::infer_domains`. Também `--infer-phases [--apply]`, `Kg::infer_phases`. |
| Sugerir grupos de sinônimos minerados dos apelidos | `kg manutencao --sinonimos` (kg.py) | `kg maintenance --synonyms` (commands/maintenance.rs) | ok | `Kg::mine_synonyms`. |
| Semear nós-âncora de serviços e documentação | `kg semear` (kg.py) | `kg seed [--dry-run]` (commands/maintenance.rs; apelido `semear`) | ok | `Kg::seed` (novo, `kg-engine/src/seed.rs`): porta `semear.py`; ids em inglês (`concept:plataforma-enginex`, `service:<repo>`, relação `part-of`). Idempotente. |
| Extrair endpoints, tabelas e eventos do código | `kg extrair [--repo] [--simular]` (kg.py, kglib/extracao) | `kg extract [--repo] [--dry-run]` (commands/maintenance.rs; apelido `extrair`) | ok | `Kg::extract`. |

### Canvas

| Ação | Python | Rust | Estado | O que falta |
|---|---|---|---|---|
| Criar canvas a partir de documento JSON | `kg canvas criar` (kg.py) | `kg canvas create --from-json [--id] [--source] [--node]` (commands/canvas.rs; apelidos `criar`, `--de-json`, `--fonte`, `--no`, `--segredo-confirmado`) | ok | `Kg::canvas_create_with`; devolve `{id, revision, warnings, url}`. |
| Atualizar canvas com patch e revisão otimista | `kg canvas atualizar` (kg.py) | `kg canvas update <id> --revision [--from-json] [--review]` (commands/canvas.rs; apelido `atualizar`) | ok | `Kg::canvas_update`. |
| Mostrar canvas, inteiro ou por seção | `kg canvas mostrar [--secao]` (kg.py) | `kg canvas show <id> [--section] [--revision] [--fields] [--format] [--max-chars] [--if-none-match]` (commands/canvas.rs; apelido `mostrar`) | ok | `Kg::read_canvas`. |
| Listar canvases (por nó ou tag) | `kg canvas listar` (kg.py) | `kg canvas list [--node] [--tag] [--fields] [--format] [--limit] [--cursor]` (commands/canvas.rs; apelido `listar`) | ok | Filtros do engine (`Kg::canvas_list`); o resumo é o do `canvas/indice.json` do snapshot (`kg_server::canvas_indexes`), o que o `viewer/build.sh` consome. |
| Texto pesquisável de cada canvas | `kg canvas textos` (kg.py) | `kg canvas texts` (commands/canvas.rs; apelido `textos`) | ok | Formato do `canvas/textos.json` (`kg_server::canvas_indexes`), o que o `viewer/build.sh` consome. |
| Diff entre duas revisões de canvas | `kg canvas diff` (kg.py) | `kg canvas diff <id> [--from] [--to]` (commands/canvas.rs; apelidos `--de`, `--para`) | ok | `Kg::canvas_diff` (extraído do MCP). |
| Buscar nos canvases | `kg canvas buscar` (kg.py) | `kg canvas search <termos…> [--limit]` (commands/canvas.rs; apelido `buscar`) | ok | `Kg::canvas_search`. |
| Remover canvas | `kg canvas remover` (kg.py) | `kg canvas remove <id> --revision` (commands/canvas.rs; apelido `remover`) | ok | `Kg::canvas_remove`. |
| Validar documento ou canvases gravados (`--estrito`) | `kg canvas validar` (kg.py) | `kg canvas validate [id] [--from-json] [--strict]` (commands/canvas.rs; apelidos `validar`, `--estrito`) | ok | `Kg::canvas_validate` (documento) e `Kg::canvas_validate_stored` (novo); sai com 1 se algum for inválido. |
| Gerar blocos DSL (nos, relacoes, dados, linha-tempo-tarefa, modelo) | `kg canvas gerar` (kg.py) | `kg canvas generate nodes|relations|data|task-timeline|template [--from-json] [--prefix] [--node] [--depth] [--task] [--canvas] [--unit] [--chart] [--title] [--cards]` (commands/canvas.rs; apelido `gerar`) | ok | `Kg::canvas_generate`; aceita também os nomes `nos|relacoes|dados|linha-tempo-tarefa|modelo`. |
| Andamento de coleção deep | `kg canvas deep` (kg.py) | `kg canvas deep <id>` (commands/canvas.rs) | ok | `Kg::canvas_deep`. |
| Exportar canvas ou seção em Markdown | `kg canvas exportar` (kg.py) | `kg canvas export <id> [--format] [--section] [--base-url]` (commands/canvas.rs; apelido `exportar`) | ok | `Kg::canvas_export`; imprime o Markdown. |
| Marcar desatualizado o canvas com fonte ou nó alterado | `kg canvas verificar` (kg.py) | `kg canvas verify [--dry-run]` (commands/canvas.rs; apelido `verificar`) | ok | `Kg::canvas_verify`. |

### Changes e specs

Todas as ações abaixo usam `Kg::changes_write` (escrita) ou `Kg::changes_read` (leitura) com a transação `tx.<método>`; o MCP já as expõe. Falta só o adaptador de CLI (a skill instalada já cita `kg spec`, `kg change` e `kg orchestrate`).

| Ação | Python | Rust | Estado | O que falta |
|---|---|---|---|---|
| Listar capacidades e requisitos vigentes | `kg spec listar` (normas/cli.py) | `kg spec list` (commands/changes.rs) | ok | `Kg::spec_index`. |
| Mostrar spec de capacidade ou requisito | `kg spec mostrar [--requisito] [--toon]` (normas/cli.py) | `kg spec show <cap> [--requirement] [--toon]` (commands/changes.rs) | ok | `Kg::spec_view`; `--toon` imprime o texto TOON. |
| Listar Changes (`--estado`) | `kg change listar` (normas/cli.py) | `kg change list [--state]` (commands/changes.rs) | ok | `Kg::changes_index`. |
| Criar Change a partir de change.toon ou JSON | `kg change criar [--simular]` (normas/cli.py) | `kg change create --from [--classifications] [--canvas] [--dry-run]` (commands/changes.rs) | ok | `tx.create`; contrato em arquivo `.toon`/JSON ou `-` (stdin). |
| Publicar nova revisão do contrato | `kg change revisar` (normas/cli.py) | `kg change revise --from --revision [--classifications] [--canvas]` (commands/changes.rs) | ok | `tx.revise`. |
| Ler a Change, por seção ou item | `kg change mostrar [--secao] [--item] [--revisao] [--toon]` (normas/cli.py) | `kg change show <id> [--section] [--item] [--revision] [--toon]` (commands/changes.rs) | ok | `Kg::change_read`. |
| Canvas publicado ou resolvido da Change | `kg change canvas` (normas/cli.py) | `kg change canvas <id> [--resolved] [--revision]` (commands/changes.rs) | ok | `tx.resolved_canvas` e `Kg::change_revision`. |
| Publicar ou regenerar a apresentação da revisão | `kg change publicar-canvas` (normas/cli.py) | `kg change publish-canvas <id> --revision [--from-json] [--narrative] [--canvas-base]` (commands/changes.rs) | ok | `tx.publish`. |
| Diferenças entre revisões do contrato | `kg change diff` (normas/cli.py) | `kg change diff <id> [--from] [--to]` (commands/changes.rs) | ok | `Kg::change_diff`. |
| O que falta para propor | `kg change validar` (normas/cli.py) | `kg change validate <id>` (commands/changes.rs) | ok | `tx.validate`; sai com 1 se a Change não está pronta. |
| Como ficariam as specs | `kg change simular` (normas/cli.py) | `kg change simulate <id>` (commands/changes.rs) | ok | `tx.simulation`. |
| Conflitos com baseline e outras Changes | `kg change conflitos` (normas/cli.py) | `kg change conflicts <id>` (commands/changes.rs) | ok | `tx.conflicts`. |
| Matriz cenário para evidência | `kg change conformidade` (normas/cli.py) | `kg change conformance <id>` (commands/changes.rs) | ok | `tx.conformance`. |
| Relatório de impacto | `kg change impacto [--profundidade]` (normas/cli.py) | `kg change impact <id> [--depth]` (commands/changes.rs) | ok | `tx.impact`. |
| Divergências entre specs e fontes | `kg change drift [--registrar]` (normas/cli.py) | `kg change drift [--record]` (commands/changes.rs) | ok | `Kg::drift_report`. |
| Propor | `kg change propor` (normas/cli.py) | `kg change propose <id> --revision` (commands/changes.rs) | ok | `tx.propose`. |
| Aprovação humana da revisão | `kg change aprovar` (normas/cli.py) | `kg change approve <id> --revision --approved-by --confirmation` (commands/changes.rs) | ok | `tx.approve`. |
| Iniciar a implementação | `kg change iniciar` (normas/cli.py) | `kg change start <id> --revision` (commands/changes.rs) | ok | `tx.start`. |
| Atualizar progresso de uma tarefa | `kg change tarefa` (normas/cli.py) | `kg change task <id> <task> <status> --revision [--note]` (commands/changes.rs) | ok | `tx.update_task`. |
| Definir a fase de planejamento | `kg change fase` (normas/cli.py) | `kg change phase <id> [<phase>] [--name] [--remove]` (commands/changes.rs) | ok | `tx.set_phase`. |
| Mudar o nível de uma tarefa | `kg change classificar` (normas/cli.py) | `kg change classify <id> <task> --level --reason --revision [--approved-by --confirmation]` (commands/changes.rs) | ok | `tx.reclassify`. |
| Registrar evidência de um cenário | `kg change evidencia` (normas/cli.py) | `kg change evidence <id> --revision --scenario --kind --result --environment [--command --justification --commit --task --source --approved-by --confirmation --from-json]` (commands/changes.rs) | ok | `tx.record_evidence`; sai com 1 se o resultado for `falhou`. |
| Rodar o teste e gravar a evidência (`--executar -- cmd`, `--dir`) | `kg change evidencia --executar` (normas/cli.py) | `kg change evidence --run [--dir] -- <cmd>` (commands/changes.rs) | ok | `Kg::change_evidence_run` (novo): confere o cenário, executa com `conformance::run_command` (900 s, dentro do workspace) e grava a evidência com tipo teste e o código de saída; sai com 1 se o teste falhar. |
| Verificar a conformidade | `kg change verificar` (normas/cli.py) | `kg change verify <id> --revision` (commands/changes.rs) | ok | `tx.verify`. |
| Arquivar, consolidando deltas nas specs | `kg change arquivar` (normas/cli.py) | `kg change archive <id> --revision` (commands/changes.rs) | ok | `tx.archive`. |
| Cancelar preservando histórico | `kg change cancelar` (normas/cli.py) | `kg change cancel <id> --reason` (commands/changes.rs) | ok | `tx.cancel`. |
| Rebase para a baseline vigente | `kg change rebase` (normas/cli.py) | `kg change rebase <id> --revision [--canvas] [--from-json]` (commands/changes.rs) | ok | `tx.rebase`. |
| Resolver conflito entre Changes | `kg change resolver` (normas/cli.py) | `kg change resolve <id> <conflict> --precedent --justification [--approved-by --confirmation]` (commands/changes.rs) | ok | `tx.resolve_conflict`. |
| Plano do que pode ser delegado agora | `kg orquestrar plano` (normas/cli.py) | `kg orchestrate plan <id> --harness` (commands/changes.rs) | ok | `Kg::orchestrate_plan`. |
| Abrir lease de uma tarefa pronta | `kg orquestrar despachar` (normas/cli.py) | `kg orchestrate dispatch <id> <task> --harness --revision [--minutes]` (commands/changes.rs) | ok | `Kg::orchestrate_dispatch`. |
| Registrar fim de uma tentativa | `kg orquestrar resultado` (normas/cli.py) | `kg orchestrate result <id> <task> --lease --result [--cause --summary --from-json]` (commands/changes.rs) | ok | `Kg::orchestrate_result`; sai com 1 se o resultado não é aceito. |
| Marcar despachos interrompidos | `kg orquestrar retomar [--assumir]` (normas/cli.py) | `kg orchestrate resume <id> [--assume]` (commands/changes.rs) | ok | `Kg::orchestrate_resume`. |
| Fechar despacho interrompido pelo estado observado | `kg orquestrar reconciliar` (normas/cli.py) | `kg orchestrate reconcile <id> <task> --decision --observed --revision` (commands/changes.rs) | ok | `Kg::orchestrate_reconcile`. |
| Importar o OpenSpec (simula por padrão, `--aplicar`) | `kg migrar openspec` (normas/cli.py, importacao.py) | — | falta | Sem engine: não há importador de OpenSpec no Rust (`kg_migrate_openspec` planejada). |
| Comparar origem com o importado | `kg migrar conferir` (normas/cli.py) | — | falta | Sem engine. |
| Desfazer importação pelo backup | `kg migrar reverter` (normas/cli.py) | — | falta | Sem engine. |
| Situação dos gates do cutover (`--aprovar`) | `kg migrar cutover` (normas/cli.py, cutover.py) | — | falta | Sem engine. |
| Devolver a autoridade ao OpenSpec | `kg migrar cutover-reverter` (normas/cli.py) | — | falta | Sem engine. |
| Registrar passo de aceitação num harness real | `kg migrar registrar-e2e` (normas/cli.py) | — | falta | Sem engine. |

### Configuração de harness

Todas usam o módulo `kg_engine::harness` (`ConfigStore`, `Adapters`, `capabilities`, `panel`); o painel HTTP está em `kg_server::config_panel`. O MCP expõe `kg_config_show` e `kg_config_open`.

| Ação | Python | Rust | Estado | O que falta |
|---|---|---|---|---|
| Abrir o painel local no navegador | `kg config abrir` (normas/cli.py, harness/painel.py) | `kg config open [--no-browser] [--directory]` (commands/config.rs) | ok | `harness::panel::open`; reaproveita o painel que responde ou inicia `kg config panel`. |
| Servir o painel em loopback | `kg config painel` (normas/cli.py) | `kg config panel [--port] [--host] [--idle] [--directory]` (commands/config.rs) | ok | `kg_server::config_panel::serve`. |
| Mostrar perfis, política e overrides | `kg config mostrar` (normas/cli.py) | `kg config show [--harness]` (commands/config.rs) | ok | `Kg::config_show`. |
| O que cada harness instalado suporta | `kg config capacidades` (normas/cli.py) | `kg config capabilities [--harness] [--directory]` (commands/config.rs) | ok | `capabilities::discover`. |
| Definir o perfil de um papel | `kg config definir` (normas/cli.py) | `kg config set --harness --role --provider --model [--effort] [--override] [--revision]` (commands/config.rs) | ok | `ConfigStore::save`. |
| Remover o perfil de um papel | `kg config remover` (normas/cli.py) | `kg config remove --harness --role [--override] [--revision]` (commands/config.rs) | ok | `ConfigStore::save`. |
| Política de escalonamento e paralelismo | `kg config politica` (normas/cli.py) | `kg config policy [--escalate yes|no] [--max-attempts] [--max-promotions] [--parallelism] [--revision]` (commands/config.rs) | ok | `ConfigStore::save`. |
| Preview do que aplicar mudaria | `kg config preview` (normas/cli.py) | `kg config preview --harness [--scope user|project]` (commands/config.rs) | ok | `Adapters::preview`. |
| Gravar agentes e comandos do harness (com backup) | `kg config aplicar` (normas/cli.py) | `kg config apply --harness [--scope] [--plan] [--force]` (commands/config.rs) | ok | `Adapters::apply`. |
| Desfazer a última aplicação | `kg config reverter` (normas/cli.py) | `kg config revert --harness [--scope] [--force]` (commands/config.rs) | ok | `Adapters::revert`. |
| Restaurar aplicação interrompida | `kg config recuperar` (normas/cli.py) | `kg config recover` (commands/config.rs) | ok | `Adapters::recover_locked`. |
| Situação da configuração aplicada (sai com 1 em divergência) | `kg config doutor` (normas/cli.py) | `kg config doctor [--directory]` (commands/config.rs) | ok | `Adapters::status` para os 3 harnesses e os 2 escopos; sai com 1 em divergência. |

### Tarefas

| Ação | Python | Rust | Estado | O que falta |
|---|---|---|---|---|
| Dossiê da tarefa | `kg tarefa dossie` (kg.py) | `kg task dossier <id>` (commands/tasks.rs) | ok | `Kg::task_dossier`. |
| Markdown pronto para PR ou ticket | `kg tarefa relatorio [--base-url]` (kg.py) | `kg task report <id> [--base-url] [--projects] [--full]` (commands/tasks.rs) | ok | `Kg::task_report_multi`; imprime o Markdown (`--full` imprime dados e Markdown em JSON). |
| Vincular ou desvincular nós, canvases e specs | `kg tarefa vincular` (kg.py) | `kg task link <id> [--node] [--canvas] [--spec] [--remove-node] [--remove-canvas] [--remove-spec] [--dry-run]` (commands/tasks.rs) | ok | `Kg::task_link`; erros em `{errors}` com saída 1; `--dry-run` não exige autor. |
| Encerrar com sínteses e absorção atômica | `kg tarefa encerrar [--de-json] [--simular]` (kg.py) | `kg task close <id> [--from-json] [--dry-run]` (commands/tasks.rs) | ok | `Kg::task_close`; o arquivo aceita `syntheses`/`absorb` (e `sinteses`/`absorver`). |

### Ciclo de UI

Engine em `kg_engine::ui_cycle` (`UiCycles`, `is_visual`), módulo próprio e não `Kg::`; o MCP também não o expõe.

| Ação | Python | Rust | Estado | O que falta |
|---|---|---|---|---|
| Detectar se a tarefa é visual | `kg ui detectar` (kg.py) | `kg ui detect [--text] [--file]` (commands/ui.rs) | ok | `ui_cycle::is_visual`. |
| Abrir o ciclo | `kg ui abrir` (kg.py) | `kg ui open --task [--requirements] [--reference] [--file] [--max-cycles]` (commands/ui.rs) | ok | `UiCycles::open`. |
| Registrar relatório de auditoria | `kg ui auditar` (kg.py) | `kg ui audit --task --from-json` (commands/ui.rs) | ok | `UiCycles::record_audit`. |
| Marcar resultado dos testes | `kg ui testes` (kg.py) | `kg ui tests --task --result ok|fail` (commands/ui.rs) | ok | `UiCycles::record_tests`. |
| Portão de fechamento (sai com 0 só se aprovado e testes ok) | `kg ui fechar` (kg.py) | `kg ui close --task` (commands/ui.rs) | ok | `UiCycles::can_close`; sai com 1 se não pode fechar. |
| Mostrar estado do ciclo | `kg ui mostrar` (kg.py) | `kg ui show --task` (commands/ui.rs) | ok | `UiCycles::load`. |
| Carga para persistir o resultado no grafo | `kg ui resumo` (kg.py) | `kg ui summary --task` (commands/ui.rs) | ok | `UiCycles::summary_for_graph`. |

### Serviço

| Ação | Python | Rust | Estado | O que falta |
|---|---|---|---|---|
| Servir o visualizador e a API | `kg servir --porta --host` (kg.py) | `kg serve --addr [--web] [--snapshot-viewer]` (commands/serve.rs) | ok | |
| Servidor MCP por stdio | `kg mcp` (kg.py) | `kg mcp` (commands/serve.rs) | ok | |

### Instalação e hooks

| Ação | Python | Rust | Estado | O que falta |
|---|---|---|---|---|
| Registrar MCP, skill, hooks e plugin nos agentes (com backup) | `kg instalar [--alvos] [--simular] [--forcar] [--dados] [--projeto]` (kg.py, instalacao.py) | `kg install [--targets] [--dry-run] [--force] [--project] [--project-dir]` (commands/setup.rs, install.rs) | ok | |
| Remover só o que o kg gerencia | `kg desinstalar` (kg.py) | `kg uninstall` (commands/setup.rs, install.rs) | ok | |
| Diagnóstico da integração por agente | `kg doutor` (kg.py) | `kg doctor` (commands/setup.rs, install.rs) | ok | |
| Skill kg instalada nos hosts (SKILL.md, canvas.md, changes.md, fluxos, papéis, prompts) | `kg instalar` (instalacao.py, `skills/kg`) | `kg install` (install.rs, `assets/skill`, 16 arquivos embutidos) | ok | Todos os comandos de CLI que a skill cita existem (`kg config open|doctor`, `kg canvas export|generate`, `kg spec`, `kg change` com `evidence --run`, `kg orchestrate`, `kg hook`, `kg about --hook`, `kg install --targets`). As ferramentas MCP `kg_migrate_*`, planejadas, seguem citadas (`kg migrar` fora do escopo). |
| Plugin opencode (hooks do host) | `kg instalar` (kglib/hooks/plugin_opencode.js) | `kg install` (install.rs, `assets/opencode-plugin.js`) | ok | |
| Evento de sessão dos hosts (inicio, editou, parada, compactar) | `kg hook <evento> --host` (kg.py, kglib/hooks) | `kg hook start\|edit\|stop\|compact --host` (commands/hooks.rs) | ok | Aceita os nomes antigos em português; `Kg::hook`. Fora do ar, imprime a saída neutra. |
| Hook de leitura: injeta conhecimento do arquivo tocado | `kg sobre --hook` (kg.py) | `kg about --hook` (commands/hooks.rs) | ok | `Kg::about_hook`. |
| Declarar sessão sem conhecimento novo | `kg nada-a-registrar --motivo --host --sessao` (kg.py) | `kg nothing-to-record --reason [--host] [--session]` (commands/hooks.rs; apelidos `nada-a-registrar`, `--motivo`, `--sessao`) | ok | Lê `KG_AGENT` (ou `KG_AGENTE`) e `KG_SESSION`. |

### Scripts auxiliares

| Ação | Python | Rust | Estado | O que falta |
|---|---|---|---|---|
| Snapshot estático do viewer, um subdiretório por projeto | `viewer/build.sh` | `viewer/build.sh` | ok | `kg canvas listar --json` e `kg canvas textos --json` (apelidos de `list` e `texts`, com `KG_PROJETO`) devolvem o formato legado que o script consome; o `graph.json` vem de `data/` (`kg export`). O script não foi alterado. |
| Subir o servidor do viewer (padrão 0.0.0.0:8765) | `sl` | `kg serve --addr 0.0.0.0:8765` | ok | O `sl` do repositório chama `kg serve` (`KG_HOST`, `KG_PORTA` e `KG_ADDR` preservados). |
| Calibrar a qualidade da busca e do briefing | `tests/apoio/qualidade_busca.py` | — | falta | Ferramenta de apoio que importa `kglib.busca` e `kglib.contexto`: sem equivalente. |
| Calibrar o detector de quase duplicatas | `tests/apoio/calibrar_duplicatas.py` | — | falta | Importa `kglib`: sem equivalente. |
| Calibrar o sugeridor de tipo de relação | `tests/apoio/calibrar_relacoes.py` | — | falta | Importa `kglib.relacoes`: sem equivalente. |
| Validar a inferência de domínio sobre dados reais | `tests/apoio/validar_dominios.py` | — | falta | Importa `kglib.dominios`: sem equivalente. |
| Medir o tamanho de contratos em TOON contra JSON | `tests/apoio/medir_toon.py` | — | falta | Depende de `kg migrar openspec`, que não existe no Rust. |
| Provedor de embeddings de teste (stdin/stdout) | `tests/apoio/embeddings_stub.py` | — | falta | Só serve aos testes da busca semântica; o Rust não tem equivalente. |
| Aceitação ponta a ponta da fase 0 num harness real | `tests/e2e/fase0.py` | — | falta | Usa `kg migrar`, que não existe na CLI Rust (`kg config`, `kg change` e `kg orchestrate` já existem). |

## UI

Resumo: 227 ações de tela (216 ok, 10 parcial, 1 falta); 36 rotas HTTP (36 ok, 0 parcial, 0 falta).

Desktop e site estático (8 itens, tabela final): 2 ok, 4 parcial, 2 falta; não entram na contagem acima.

Notas de leitura:
- Referência: `/home/rafael/kg/knowledge/viewer`, incluindo as alterações não commitadas (linha do tempo do roadmap, seletor "Arestas" do grafo). O viewer antigo não tem service worker nem manifest.
- Telas em `apps/web/src/views/` (grafo, início, projetos, busca, tarefas, canvas, changes e specs, roadmap, configuração, listas), ligadas em `screens.tsx`. Base: rotas por hash (`router.ts`), dados tipados (`api.ts`, `data.ts`), componentes (`components/ui.tsx`), textos (`i18n.ts`), tema (`theme.ts`, `themes.css`), folhas do celular (`layers.ts`) e service worker (`sw.ts`).
- Conferência de 2026-12-10: as ações de grafo (tarefa e fonte), início, projetos, tarefas, leitor (fontes e Markdown), Changes, specs e roadmap foram exercitadas no navegador contra as rotas reais do `kg serve` (banco temporário com cópias de `data/`; desktop, e iPhone nas telas com variação móvel), comparando com o viewer antigo em `/live/<p>/`. As parciais têm a limitação descrita na linha.
- Rust: `/live/<p>/*` serve o viewer antigo contra o banco (compatibilidade), incluindo aliases de home, roadmap, tarefas, Changes, specs, fontes e Markdown; `/live/projetos.json` expõe os resumos. O painel de configuração continua separado e não é servido na origem do `kg serve`.

### Tela: Grafo (`knowledge/viewer/index.html`)

| Ação | Viewer (JS) | React | Estado | O que falta |
|---|---|---|---|---|
| Ver o grafo com nós por tipo (cor e forma), anel de status e tamanho por grau | `render.js`, `tema.js` | `apps/web/src/views/graph/engine.ts` | ok |  |
| Layout de forças determinístico, com cache de posições e inclusão incremental | `render.js` | `apps/web/src/views/graph/engine.ts` | ok |  |
| Trocar layout (forças, concêntrico, hierárquico, por domínio) e "próximo layout" (l) | `ui.js`, `comandos.js` | `apps/web/src/views/graph/engine.ts`, `apps/web/src/views/graph/Sidebar.tsx`, `apps/web/src/views/graph/commands.ts` | ok |  |
| Reorganizar o layout (recalcular) | `ui.js` | `apps/web/src/views/graph/engine.ts`, `apps/web/src/views/graph/Stage.tsx` | ok |  |
| Ajustar repulsão e repulsão entre domínios (sliders) | `ui.js`, `render.js` | `apps/web/src/views/graph/Sidebar.tsx`, `apps/web/src/views/graph/engine.ts` | ok |  |
| Escolher o traçado das arestas (automático, retas, suaves, curvas) — novo, não commitado | `ui.js`, `estado.js`, `render.js` | `apps/web/src/views/graph/Sidebar.tsx`, `apps/web/src/views/graph/engine.ts`, `apps/web/src/views/graph/state.ts` | ok |  |
| Agrupar nós por domínio, repo, tipo, tag ou comunidade (Louvain) | `grupos.js`, `render.js` | `apps/web/src/views/graph/model.ts`, `apps/web/src/views/graph/engine.ts`, `apps/web/src/views/graph/Sidebar.tsx` | ok |  |
| Recolher e expandir um grupo (duplo clique ou toolbar) | `ui.js`, `render.js` | `apps/web/src/views/graph/engine.ts`, `apps/web/src/views/GraphView.tsx`, `apps/web/src/views/graph/commands.ts` | ok |  |
| Regiões translúcidas de domínio e grade técnica | `fundo.js` | `apps/web/src/views/graph/backdrop.ts`, `apps/web/src/views/graph/Sidebar.tsx` | ok |  |
| Recolher e expandir a vizinhança de um hub (duplo clique) | `render.js` | `apps/web/src/views/graph/model.ts`, `apps/web/src/views/graph/engine.ts`, `apps/web/src/views/GraphView.tsx` | ok |  |
| Arrastar um nó para fixá-lo e desafixar (u) | `render.js`, `comandos.js` | `apps/web/src/views/graph/engine.ts`, `apps/web/src/views/graph/commands.ts` | ok |  |
| Rótulos inteligentes (prioridade e sem colisão conforme o zoom) | `rotulos.js` | `apps/web/src/views/graph/engine.ts` | ok |  |
| Hover card de nó e de relação | `rotulos.js` | `apps/web/src/views/graph/Stage.tsx`, `apps/web/src/views/graph/engine.ts` | ok |  |
| Aproximar, afastar, ajustar à tela, centralizar na seleção e redefinir a visão | `ui.js` | `apps/web/src/views/graph/Stage.tsx`, `apps/web/src/views/graph/commands.ts` | ok |  |
| Minimapa com clique, arraste e setas (m) | `minimapa.js` | `apps/web/src/views/graph/Stage.tsx`, `apps/web/src/views/graph/backdrop.ts` | ok |  |
| Reduzir movimento (preferência que vale sobre a do sistema) | `movimento.js` | `apps/web/src/views/graph/Sidebar.tsx`, `apps/web/src/views/graph/engine.ts`, `apps/web/src/views/graph/state.ts` | ok |  |
| Filtrar por tipo de nó (chips, todos/nenhum, contagem facetada) | `ui.js`, `dados.js` | `apps/web/src/views/graph/Sidebar.tsx`, `apps/web/src/views/graph/model.ts` | ok |  |
| Filtrar por domínio (chips, todos/nenhum, contagem facetada) | `ui.js`, `dados.js` | `apps/web/src/views/graph/Sidebar.tsx`, `apps/web/src/views/graph/model.ts` | ok |  |
| Filtrar por status efetivo (ativo, vencido, suspeito, obsoleto) | `ui.js` | `apps/web/src/views/graph/Sidebar.tsx`, `apps/web/src/views/graph/model.ts` | ok |  |
| Filtrar por tipo de relação | `ui.js` | `apps/web/src/views/graph/Sidebar.tsx`, `apps/web/src/views/graph/model.ts` | ok |  |
| Filtrar por tags e por tarefa, com busca na lista e link para a página da tarefa | `ui.js` | `apps/web/src/views/graph/Sidebar.tsx`, `apps/web/src/views/graph/model.ts` | ok |  |
| Filtrar por repo das fontes | `ui.js` | `apps/web/src/views/graph/Sidebar.tsx`, `apps/web/src/views/graph/model.ts` | ok |  |
| Filtrar por nível, proximidade mínima, "vence em N dias" e limite de nós | `ui.js`, `dados.js` | `apps/web/src/views/graph/Sidebar.tsx`, `apps/web/src/views/graph/model.ts` | ok |  |
| Chips de filtros ativos removíveis e "Limpar filtros" | `ui.js` | `apps/web/src/views/graph/Stage.tsx`, `apps/web/src/views/graph/Sidebar.tsx` | ok |  |
| Estado do grafo na URL (filtros, layout, lente, modo, seleção, canvas) | `estado.js`, `app.js` | `apps/web/src/views/graph/state.ts`, `apps/web/src/views/GraphView.tsx` | ok |  |
| Lentes de cor (confiança, idade, procedência, autor, cobertura) e cor por tipo ou domínio | `lentes.js`, `dados.js` | `apps/web/src/views/graph/model.ts`, `apps/web/src/views/graph/Sidebar.tsx`, `apps/web/src/views/graph/engine.ts` | ok |  |
| Legenda dinâmica clicável (filtra pela faixa) | `ui.js` | `apps/web/src/views/graph/Sidebar.tsx` | ok |  |
| Buscar no grafo pelo campo do cabeçalho: destaque, contador "n de m", Enter e Shift+Enter, lista com motivo de oculto | `ui.js`, `busca.js` | `apps/web/src/views/graph/Header.tsx`, `apps/web/src/views/GraphView.tsx` | ok |  |
| Selecionar nó ou relação com destaque da vizinhança (entrada e saída) | `render.js` | `apps/web/src/views/graph/engine.ts`, `apps/web/src/views/GraphView.tsx` | ok |  |
| Focar no nó: duplo clique ou f, com pulso nas conexões | `render.js`, `comandos.js` | `apps/web/src/views/GraphView.tsx`, `apps/web/src/views/graph/engine.ts`, `apps/web/src/views/graph/commands.ts` | ok |  |
| Modo Mapa do ecossistema (volta ao panorama) | `comandos.js` | `apps/web/src/views/graph/commands.ts`, `apps/web/src/views/GraphView.tsx` | ok |  |
| Modo Visão por domínio | `comandos.js` | `apps/web/src/views/graph/commands.ts`, `apps/web/src/views/GraphView.tsx` | ok |  |
| Análise de impacto de um nó (impactados, profundidade 1–6, por tipo de relação) | `exploracao.js`, `painel.js` | `apps/web/src/views/graph/model.ts`, `apps/web/src/views/graph/Inspector.tsx`, `apps/web/src/views/GraphView.tsx` | ok |  |
| Ver dependências de um nó | `exploracao.js`, `painel.js` | `apps/web/src/views/graph/model.ts`, `apps/web/src/views/graph/Inspector.tsx` | ok |  |
| Caminho entre dois nós (direcionado ou ignorando direção) | `exploracao.js`, `painel.js` | `apps/web/src/views/graph/model.ts`, `apps/web/src/views/graph/Inspector.tsx`, `apps/web/src/views/GraphView.tsx` | ok |  |
| Barra de status com modo ativo e resumo (domínios, nós, relações) | `ui.js` | `apps/web/src/views/graph/Stage.tsx` | ok |  |
| Toolbar flutuante contextual junto da seleção | `toolbar.js` | `apps/web/src/views/graph/Stage.tsx`, `apps/web/src/views/graph/commands.ts` | ok |  |
| Abrir o painel do nó: resumo, detalhes em Markdown, tags e apelidos | `painel.js` | `apps/web/src/views/graph/Inspector.tsx` | ok |  |
| Ações rápidas do nó (focar, impacto, dependências, caminho, copiar id) | `painel.js`, `comandos.js` | `apps/web/src/views/graph/Inspector.tsx` | ok |  |
| Abas do inspector (Geral, Relações, Dependências, Impacto) com aba lembrada | `painel.js` | `apps/web/src/views/graph/Inspector.tsx` | ok |  |
| Relações de saída e de entrada agrupadas por tipo e categoria, por proximidade | `painel.js` | `apps/web/src/views/graph/Inspector.tsx` | ok |  |
| Vizinhos a dois saltos ("via") | `painel.js`, `exploracao.js` | `apps/web/src/views/graph/Inspector.tsx`, `apps/web/src/views/graph/model.ts` | ok |  |
| Fontes do nó e da relação (lista com repo, caminho, linhas, commit, hash) | `painel.js`, `fontes.js` | `apps/web/src/views/graph/Inspector.tsx` | ok |  |
| Expandir o trecho de uma fonte com selo de estado (sob demanda) | `fontes.js` | `apps/web/src/views/graph/Inspector.tsx` | ok |  |
| Ciclo de vida do item (status, nível, validação, próxima revisão, divergências, histórico) | `painel.js` | `apps/web/src/views/graph/Inspector.tsx` | ok |  |
| Comando de revalidação com "Copiar comando" | `painel.js` | `apps/web/src/views/graph/Inspector.tsx` | ok |  |
| Métricas e gráficos do nó (relações por tipo, vizinhos por tipo, revisões acumuladas) | `painel.js`, `graficos.js` | `apps/web/src/views/graph/Inspector.tsx`, `apps/web/src/components/Charts.tsx` | ok |  |
| Posição do nó na hierarquia ("parte-de") e valor do nó na lente ativa | `painel.js`, `lentes.js` | `apps/web/src/views/graph/Inspector.tsx`, `apps/web/src/views/graph/model.ts` | ok |  |
| Ver canvases que explicam o nó e abri-los ao lado do grafo | `painel.js`, `espaco.js` | `apps/web/src/views/graph/Inspector.tsx` | ok |  |
| Histórico de seleção com voltar e avançar no cabeçalho do inspector | `painel.js` | `apps/web/src/views/graph/Inspector.tsx`, `apps/web/src/views/GraphView.tsx` | ok |  |
| Detalhes de uma relação (origem → tipo → destino, categoria, proximidade, fontes, ciclo) | `painel.js` | `apps/web/src/views/graph/Inspector.tsx` | ok |  |
| Detalhes de relação agregada e de grupo | `painel.js` | `apps/web/src/views/graph/Inspector.tsx` | ok |  |
| Recolher e redimensionar barra lateral e inspector (`[`, `]`, alças com teclado) | `ui.js` | `apps/web/src/views/graph/Sidebar.tsx`, `apps/web/src/views/graph/Inspector.tsx`, `apps/web/src/views/graph/commands.ts`, `apps/web/src/views/graph/state.ts` | ok |  |
| Modo Mudanças: período (24h, 7d, 30d ou data), painel por dia, marcas criado e alterado no grafo | `mudancas.js` | `apps/web/src/views/graph/Header.tsx`, `apps/web/src/views/graph/Inspector.tsx`, `apps/web/src/views/GraphView.tsx` | ok |  |
| Lista de canvases na barra lateral, com busca e "só do nó selecionado" | `espaco.js` | `apps/web/src/views/graph/Sidebar.tsx`, `apps/web/src/views/graph/Inspector.tsx` | ok |  |
| Abrir canvas encaixado ao lado do grafo (abas Inspector e Canvas), enquadrar nós, abrir avulso, fechar | `espaco.js` | `apps/web/src/views/graph/Inspector.tsx`, `apps/web/src/views/canvas/Embedded.tsx` | ok |  |
| Trilhas: lista, condutor (introdução, anterior, próximo, abrir passo) e progresso local | `trilhas.js` | `apps/web/src/views/graph/Sidebar.tsx`, `apps/web/src/views/graph/Trails.tsx`, `apps/web/src/views/GraphView.tsx` | parcial | ligação completa no código (índice de canvases, lista da barra lateral, condutor); falta conferir com um canvas de trilha real, que não há nos dados de teste |
| Indicador "grafo atualizado há…" no cabeçalho | `ui.js` | `apps/web/src/views/graph/Header.tsx`, `apps/web/src/views/graph/model.ts` | ok |  |
| Erro de carga com opção de tentar de novo | `app.js` | `apps/web/src/components/ui.tsx` | ok |  |

### Tela: Início (`knowledge/viewer/inicio.html`)

| Ação | Viewer (JS) | React | Estado | O que falta |
|---|---|---|---|---|
| Ver totais do projeto (nós, relações, canvases) | `inicio.js` | `apps/web/src/views/home/HomeView.tsx` | ok |  |
| Ver os indicadores de 7 dias (escritas com variação, itens tocados, criados, agentes) | `inicio.js` | `apps/web/src/views/home/HomeView.tsx` | ok |  |
| Ver o gráfico de escritas por dia | `inicio.js`, `graficos.js` | `apps/web/src/views/home/HomeView.tsx`, `apps/web/src/components/Charts.tsx` | ok |  |
| Ver onde mudou na semana (escritas por domínio) | `inicio.js` | `apps/web/src/views/home/HomeView.tsx` | ok |  |
| Ver quem escreveu (ranking por agente) | `inicio.js` | `apps/web/src/views/home/HomeView.tsx` | ok |  |
| Ver tarefas com mais escrita, com link para a tarefa | `inicio.js` | `apps/web/src/views/home/HomeView.tsx` | ok |  |
| Ver últimas mudanças agrupadas por dia (hoje, ontem), com verbo, natureza e autor | `inicio.js` | `apps/web/src/views/home/HomeView.tsx`, `apps/web/src/views/home/model.ts` | ok |  |
| Abrir as mudanças da semana no grafo (`#mud=7d`) | `inicio.js` | `apps/web/src/views/home/HomeView.tsx` | ok |  |
| Abrir o grafo e saltar entre Início, Grafo, Buscar, Changes, Roadmap e Tarefas | `inicio.js` | `apps/web/src/components/Shell.tsx`, `apps/web/src/screens.tsx` | ok |  |
| Ver itens vencidos e suspeitos a revisar (tela própria do React) | — | `apps/web/src/views/Lists.tsx` | ok |  |

### Tela: Projetos (`knowledge/viewer/home.html`)

| Ação | Viewer (JS) | React | Estado | O que falta |
|---|---|---|---|---|
| Listar projetos com nós, relações e canvases | `home.html` | `apps/web/src/views/home/ProjectsView.tsx` | ok |  |
| Ver indicadores por projeto (vencidos, suspeitos, changes abertas, escritas em 7 dias) | `home.html` | `apps/web/src/views/home/ProjectsView.tsx` | ok |  |
| Ver as trilhas de cada projeto e abri-las no passo 1 | `home.html` | `apps/web/src/views/home/ProjectsView.tsx` | ok |  |
| Abrir um projeto | `home.html` | `apps/web/src/views/home/ProjectsView.tsx` | ok |  |

### Tela: Busca (`knowledge/viewer/busca.html`)

| Ação | Viewer (JS) | React | Estado | O que falta |
|---|---|---|---|---|
| Buscar nós e canvases (sem acento, sinônimos, radicais) | `pagina-busca.js`, `busca.js` | `apps/web/src/views/search/SearchView.tsx` | ok |  |
| Ver trechos com os termos destacados | `pagina-busca.js` | `apps/web/src/views/search/Results.tsx` | ok |  |
| Ver seções de canvas que casaram, com trecho | `pagina-busca.js` | `apps/web/src/views/search/Results.tsx` | ok |  |
| Filtrar por facetas (natureza, tipo, domínio, status, tarefa) com contagem | `pagina-busca.js` | `apps/web/src/views/search/Facets.tsx`, `apps/web/src/views/search/model.ts` | ok |  |
| Limpar ou remover filtros quando nada é encontrado | `pagina-busca.js` | `apps/web/src/views/search/SearchView.tsx` | ok |  |
| Ver aviso de resultado parcial (termos ausentes) | `pagina-busca.js` | `apps/web/src/views/search/SearchView.tsx` | ok |  |
| Ver destaque do melhor nó (vizinhos, canvases, abrir no grafo, ver vizinhança) | `pagina-busca.js` | `apps/web/src/views/search/Featured.tsx` | ok |  |
| Carregar mais resultados | `pagina-busca.js` | `apps/web/src/views/search/SearchView.tsx` | ok |  |
| Atalho `/` para a busca, setas e Enter percorrem os resultados | `pagina-busca.js` | `apps/web/src/views/search/SearchView.tsx` | ok |  |
| Consulta e filtros na URL (compartilháveis) | `pagina-busca.js` | `apps/web/src/views/search/SearchView.tsx` | ok |  |
| Abrir o resultado no grafo | `pagina-busca.js` | `apps/web/src/views/search/Results.tsx` | ok |  |

### Tela: Tarefas (`knowledge/viewer/tarefa.html`)

| Ação | Viewer (JS) | React | Estado | O que falta |
|---|---|---|---|---|
| Ver o índice de tarefas em cartões, agrupados por faixa de tempo | `pagina-tarefa.js` | `apps/web/src/views/tasks/TasksIndex.tsx`, `apps/web/src/views/tasks/model.ts` | ok |  |
| Ver totais (nós, canvases, specs, pendentes) | `pagina-tarefa.js` | `apps/web/src/views/tasks/TasksIndex.tsx`, `apps/web/src/views/tasks/Parts.tsx` | ok |  |
| Buscar tarefa por id ou assunto | `pagina-tarefa.js` | `apps/web/src/views/tasks/TasksIndex.tsx`, `apps/web/src/views/tasks/model.ts` | ok |  |
| Filtrar tarefas abertas ou encerradas | `pagina-tarefa.js` | `apps/web/src/views/tasks/TasksIndex.tsx` | ok |  |
| Abrir uma tarefa: estado, período, autores, contagens, sínteses | `pagina-tarefa.js` | `apps/web/src/views/tasks/TaskPage.tsx`, `apps/web/src/views/tasks/Parts.tsx` | ok |  |
| Ver decisões, regras e fluxos, conhecimento da tarefa | `pagina-tarefa.js` | `apps/web/src/views/tasks/TaskPage.tsx`, `apps/web/src/views/tasks/Parts.tsx` | ok |  |
| Ver canvases, specs e pendentes da tarefa | `pagina-tarefa.js` | `apps/web/src/views/tasks/TaskPage.tsx`, `apps/web/src/views/tasks/Parts.tsx` | ok |  |
| Ver as relações entre os nós da tarefa | `pagina-tarefa.js` | `apps/web/src/views/tasks/TaskPage.tsx` | ok |  |
| Navegar pelo índice de seções da tarefa | `pagina-tarefa.js` | `apps/web/src/views/tasks/TaskPage.tsx`, `apps/web/src/styles/tasks.css` | ok |  |
| Copiar o Markdown da tarefa | `pagina-tarefa.js` | `apps/web/src/views/tasks/TaskPage.tsx` | ok |  |

### Tela: Canvas, leitor (`knowledge/viewer/canvas.html`)

| Ação | Viewer (JS) | React | Estado | O que falta |
|---|---|---|---|---|
| Ver a galeria de canvases (título, estado, revisão, tags, nós) | `leitor/galeria.js` | `apps/web/src/views/canvas/CanvasGallery.tsx` | ok |  |
| Buscar canvases na galeria | `leitor/galeria.js` | `apps/web/src/views/canvas/CanvasGallery.tsx` | ok |  |
| Filtrar a galeria por nó ou tag, com chips removíveis | `leitor/galeria.js` | `apps/web/src/views/canvas/CanvasGallery.tsx` | ok |  |
| Abrir um canvas (cabeçalho com estado, revisão, autor, tags) | `leitor/app.js` | `apps/web/src/views/canvas/CanvasReader.tsx` | ok |  |
| Ver "Explica:" com os nós ligados, título e status | `leitor/app.js`, `leitor/nucleo.js` | `apps/web/src/views/canvas/CanvasReader.tsx`, `apps/web/src/components/NodeRef.tsx` | ok |  |
| Ver aviso de canvas desatualizado e apoio suspeito (nós com divergência) | `leitor/app.js` | `apps/web/src/views/canvas/CanvasReader.tsx` | ok |  |
| Ler em modo contínuo, com índice de seções | `leitor/app.js`, `leitor/leitura.js` | `apps/web/src/views/canvas/CanvasReader.tsx`, `apps/web/src/views/canvas/ReadingIndex.tsx`, `apps/web/src/views/canvas/useReading.ts` | ok |  |
| Modo Foco: uma seção por vez, com ←/→ | `leitor/app.js` | `apps/web/src/views/canvas/ReadingIndex.tsx`, `apps/web/src/views/canvas/useReading.ts` | ok |  |
| Progresso de leitura e "Continuar em…" | `leitor/app.js` | `apps/web/src/views/canvas/ReadingIndex.tsx`, `apps/web/src/canvas/reading.ts` | ok |  |
| Abrir direto numa seção pela URL (`#secao=`) | `leitor/leitura.js` | `apps/web/src/views/canvas/useReading.ts` | ok |  |
| Destaques semânticos (termos por papel) com legenda | `leitor/semantica.js` | `apps/web/src/canvas/semantics.ts`, `apps/web/src/components/Highlight.tsx`, `apps/web/src/views/canvas/CanvasReader.tsx` | ok |  |
| Ver "Sobre este canvas": histórico de revisões e fontes do canvas | `leitor/app.js` | `apps/web/src/views/canvas/CanvasReader.tsx`, `apps/web/src/views/canvas/Sources.tsx` | ok |  |
| Abrir uma revisão guardada (`?rev=`) | `leitor/app.js` | `apps/web/src/views/canvas/CanvasReader.tsx` | ok |  |
| Ver diferenças entre duas revisões (r de → r para) | `leitor/diferencas.js` | `apps/web/src/views/canvas/Diff.tsx` | ok |  |
| Comparar dois canvases lado a lado (colunas alinhadas, abas no celular) | `leitor/diferencas.js`, `leitor/app.js` | `apps/web/src/views/canvas/Diff.tsx` | ok |  |
| Atualização ao vivo (sondagem a cada 3 s e aviso de nova revisão) | `leitor/app.js` | `apps/web/src/views/canvas/CanvasReader.tsx` | ok |  |
| Exportar o canvas em HTML autocontido, do documento, da seção ou do bloco | `leitor/exportar.js` | `apps/web/src/canvas/export.ts`, `apps/web/src/components/ExportMenu.tsx` | ok |  |
| Exportar em SVG ou PNG (documento, seção, bloco, ou imagem de um diagrama) | `leitor/exportar.js` | `apps/web/src/canvas/export.ts`, `apps/web/src/components/ExportMenu.tsx` | ok |  |
| Exportar em Markdown (rota `.md` do kg) | `leitor/exportar.js` | `apps/web/src/canvas/export.ts`, `apps/web/src/components/ExportMenu.tsx` | ok |  |
| Imprimir ou salvar como PDF (abre sanfonas e fontes antes) | `leitor/exportar.js` | `apps/web/src/styles/canvas.css`, `apps/web/src/views/canvas/CanvasReader.tsx` | ok |  |
| Tocar o roteiro passo a passo sobre o diagrama (tocar, pausar, voltar, avançar, velocidade, cena, ramificar, comentários, câmera) | `leitor/roteiro.js`, `leitor/roteiro-estado.js` | `apps/web/src/views/canvas/ScriptPlayer.tsx`, `apps/web/src/canvas/script.ts`, `apps/web/src/canvas/script-apply.ts` | ok |  |
| Exportar o roteiro como vídeo WebM | `leitor/exportar-video.js` | `apps/web/src/canvas/export.ts`, `apps/web/src/views/canvas/ScriptPlayer.tsx` | ok |  |
| Ler a documentação profunda: índice, capítulos, níveis, cobertura, alegações e evidências | `leitor/deep.js` | `apps/web/src/views/canvas/Deep.tsx` | ok |  |
| Ver o canvas no celular (descrição recolhida, índice como folha, barras que somem ao rolar) | `leitor/app.js` | `apps/web/src/views/canvas/CanvasReader.tsx`, `apps/web/src/views/canvas/ReadingIndex.tsx`, `apps/web/src/styles/canvas.css` | ok |  |
| Bloco `markdown` (Markdown sanitizado) | `leitor/blocos.js` | `apps/web/src/components/CanvasBlocks.tsx` | ok |  |
| Bloco `cabecalho` | `leitor/blocos.js` | `apps/web/src/components/CanvasBlocks.tsx` | ok |  |
| Bloco `destaque` (título, subtítulo, importância) | `leitor/blocos.js` | `apps/web/src/components/CanvasBlocks.tsx` | ok |  |
| Bloco `aviso` (variantes) | `leitor/blocos.js` | `apps/web/src/components/CanvasBlocks.tsx` | ok |  |
| Bloco `lista` (ordenada ou não) | `leitor/blocos.js` | `apps/web/src/components/CanvasBlocks.tsx` | ok |  |
| Bloco `checklist` com marcação e progresso | `leitor/blocos.js` | `apps/web/src/components/CanvasBlocks.tsx` | ok |  |
| Bloco `tabela` (legenda, região rolável) | `leitor/blocos.js` | `apps/web/src/components/CanvasBlocks.tsx` | ok |  |
| Bloco `codigo` (arquivo, linguagem, linhas, copiar) | `leitor/blocos.js` | `apps/web/src/components/CodeBlock.tsx`, `apps/web/src/components/CanvasBlocks.tsx` | ok |  |
| Bloco `metrica` (valor, variação, tendência) | `leitor/blocos.js` | `apps/web/src/components/CanvasBlocks.tsx` | ok |  |
| Bloco `cartoes` (com link para nó) | `leitor/blocos.js` | `apps/web/src/components/CanvasBlocks.tsx` | ok |  |
| Bloco `etapas` | `leitor/blocos.js` | `apps/web/src/components/CanvasBlocks.tsx` | ok |  |
| Bloco `comparacao` (colunas, destaque) | `leitor/blocos.js` | `apps/web/src/components/CanvasBlocks.tsx` | ok |  |
| Bloco `abas` | `leitor/blocos.js` | `apps/web/src/components/CanvasBlocks.tsx` | ok |  |
| Bloco `sanfona` | `leitor/blocos.js` | `apps/web/src/components/CanvasBlocks.tsx` | ok |  |
| Bloco `arvore` | `leitor/blocos.js` | `apps/web/src/components/CanvasBlocks.tsx` | ok |  |
| Bloco `grade` (composição automática de colunas) | `leitor/blocos.js`, `leitor/composicao.js` | `apps/web/src/canvas/composition.ts`, `apps/web/src/components/CanvasBlocks.tsx` | ok |  |
| Bloco `grafo` (recorte do grafo com vizinhos, profundidade e relações) | `leitor/blocos.js`, `leitor/diagrama.js` | `apps/web/src/components/Diagram.tsx`, `apps/web/src/components/CanvasBlocks.tsx` | ok |  |
| Bloco `diagrama` com layout automático, zoom, tela cheia, seleção de nó, lista textual e selo de procedência | `leitor/diagrama.js`, `leitor/layout.js` | `apps/web/src/components/Diagram.tsx`, `apps/web/src/canvas/layout.ts` | ok |  |
| Bloco `visual`, padrão `barras` | `leitor/visuais.js`, `graficos.js` | `apps/web/src/components/Visuals.tsx`, `apps/web/src/components/Charts.tsx` | ok |  |
| Bloco `visual`, padrão `pizza` | `leitor/visuais.js`, `graficos.js` | `apps/web/src/components/Visuals.tsx`, `apps/web/src/components/Charts.tsx` | ok |  |
| Bloco `visual`, padrões `linhas` e `area` | `leitor/visuais.js`, `graficos.js` | `apps/web/src/components/Visuals.tsx`, `apps/web/src/components/Charts.tsx` | ok |  |
| Bloco `visual`, padrões `dispersao` e `histograma` | `leitor/visuais.js`, `graficos.js` | `apps/web/src/components/Visuals.tsx`, `apps/web/src/components/Charts.tsx` | ok |  |
| Gráfico alimentado por medições (`medicoes` do bloco `visual`) | `medicoes.js`, `leitor/visuais.js` | `apps/web/src/components/Visuals.tsx`, `apps/web/src/canvas/measurements.ts` | ok |  |
| Bloco `visual`, padrão `matriz` | `leitor/visuais.js` | `apps/web/src/components/Visuals.tsx` | ok |  |
| Bloco `visual`, padrão `espectro` | `leitor/visuais.js` | `apps/web/src/components/Visuals.tsx` | ok |  |
| Bloco `visual`, padrão `linha-tempo` | `leitor/visuais.js` | `apps/web/src/components/CanvasBlocks.tsx` | ok |  |
| Bloco `visual`, padrão `antes-depois` | `leitor/visuais.js` | `apps/web/src/components/CanvasBlocks.tsx` | ok |  |
| Bloco `visual`, padrão `sequencia` | `leitor/visuais.js` | `apps/web/src/components/Visuals.tsx` | ok |  |
| Bloco `visual`, padrão `codigo-anotado` | `leitor/visuais.js` | `apps/web/src/components/CanvasBlocks.tsx` | ok |  |
| Bloco `visual`, padrão `anatomia` | `leitor/visuais.js` | `apps/web/src/components/CanvasBlocks.tsx` | ok |  |
| Bloco `visual`, padrão `vista-explodida` | `leitor/visuais.js` | `apps/web/src/components/CanvasBlocks.tsx` | ok |  |
| Bloco `visual`, padrões `maquina-estados`, `arvore-decisao`, `fluxo-dados` e `causa-efeito` | `leitor/visuais.js`, `leitor/diagrama.js` | `apps/web/src/components/Visuals.tsx`, `apps/web/src/components/Diagram.tsx` | ok |  |
| Ver o selo de procedência (inferido, hipotético) em nós e arestas | `leitor/diagrama.js`, `leitor/visuais.js` | `apps/web/src/components/Diagram.tsx`, `apps/web/src/components/Visuals.tsx` | ok |  |
| Abrir um nó do grafo a partir de um bloco | `leitor/nucleo.js` | `apps/web/src/components/CanvasBlocks.tsx` | ok |  |

### Tela: Changes e specs (`knowledge/viewer/changes.html`)

| Ação | Viewer (JS) | React | Estado | O que falta |
|---|---|---|---|---|
| Ver a lista de Changes agrupada por estado, da mais recente à mais antiga | `changes.js` | `apps/web/src/views/changes/ChangesList.tsx` | ok |  |
| Buscar Change por título ou id | `changes.js` | `apps/web/src/views/changes/ChangesList.tsx` | ok |  |
| Filtrar Changes por estado | `changes.js` | `apps/web/src/views/changes/ChangesList.tsx` | ok |  |
| Ver os indicadores (Changes, tarefas concluídas, capacidades) e o pipeline por fase do ciclo, clicável | `changes.js` | `apps/web/src/views/changes/ChangesList.tsx` | ok |  |
| Ver a prévia lateral de uma Change (objetivo, progresso, revisão, capacidades) | `changes.js` | `apps/web/src/views/changes/ChangesList.tsx` | ok |  |
| Ver alertas (canvas desatualizado, conflito bloqueante, verificação desatualizada) | `changes.js` | `apps/web/src/views/changes/Chrome.tsx`, `apps/web/src/views/changes/model.ts` | ok |  |
| Abrir uma Change: estado, id, revisão, objetivo | `changes.js` | `apps/web/src/views/changes/ChangePage.tsx` | ok |  |
| Ver o ciclo de vida com a fase atual | `changes.js` | `apps/web/src/views/changes/ChangePage.tsx` | ok |  |
| Ver a ficha (progresso, aprovação, verificação, conflitos, apresentação) | `changes.js` | `apps/web/src/views/changes/ChangePage.tsx` | ok |  |
| Ler as seções da Change (escopo, requisitos, decisões, tarefas, fluxo, progresso) | `changes.js` | `apps/web/src/views/changes/ChangePage.tsx`, `apps/web/src/canvas/normative.ts` | ok |  |
| Ver o impacto de uma Change (nós, specs e Changes afetados) | `changes.js` | `apps/web/src/views/changes/ChangePage.tsx` | ok |  |
| Ver a conformidade e a verificação cenário a cenário | `changes.js` | `apps/web/src/views/changes/ChangePage.tsx` | ok |  |
| Ver tarefas da Change (DAG, nível, status) | `changes.js` | `apps/web/src/views/changes/ChangePage.tsx` | ok |  |
| Navegar pelo índice lateral de seções, que acompanha a rolagem | `changes.js` | `apps/web/src/views/changes/Reading.tsx` | ok |  |
| Trocar a revisão exibida da Change | `changes.js` | `apps/web/src/views/changes/ChangePage.tsx` | ok |  |
| Comparar duas revisões da Change (antes e depois, normativo) | `changes.js` | `apps/web/src/views/changes/ChangePage.tsx` | ok |  |
| Ver a auditoria da Change (operações, sessão, tarefa) | `changes.js` | `apps/web/src/views/changes/ChangePage.tsx` | ok |  |
| Ver as specs vigentes por domínio, com busca e aviso de autoridade (OpenSpec ou kg) | `changes.js` | `apps/web/src/views/changes/Specs.tsx` | ok |  |
| Abrir uma spec: requisitos, cenários (WHEN, THEN), força normativa, nós ligados, histórico, removidos | `changes.js` | `apps/web/src/views/changes/Specs.tsx` | ok |  |
| Abrir o canvas da Change e o nó citado a partir de requisitos e seções | `changes.js` | `apps/web/src/views/changes/ChangePage.tsx`, `apps/web/src/components/NodeRef.tsx` | ok |  |

### Tela: Roadmap (`knowledge/viewer/roadmap.html`)

| Ação | Viewer (JS) | React | Estado | O que falta |
|---|---|---|---|---|
| Ver o roadmap por fase: linha de Changes (nó por Change) com raias | `roadmap.js` | `apps/web/src/views/roadmap/Timeline.tsx` | ok |  |
| Ver os capítulos (fases) com andamento e saltar à primeira Change da fase | `roadmap.js` | `apps/web/src/views/roadmap/RoadmapView.tsx` | ok |  |
| Filtrar por estado e por "Prontas para começar" | `roadmap.js` | `apps/web/src/views/roadmap/RoadmapView.tsx` | ok |  |
| Selecionar uma Change: foco (título, capítulo, progresso) e conexões de dependência e dependentes | `roadmap.js` | `apps/web/src/views/roadmap/Stage.tsx`, `apps/web/src/views/roadmap/Timeline.tsx` | ok |  |
| Ver o detalhe da Change (aguarda N dependências, pronta, dependências e dependentes navegáveis, abrir Change) | `roadmap.js` | `apps/web/src/views/roadmap/Detail.tsx` | ok |  |
| Navegar: anterior, seguinte, "ir ao agora", posição | `roadmap.js` | `apps/web/src/views/roadmap/Dock.tsx` | ok |  |
| Assistir (reprodução automática pela linha) e Espaço | `roadmap.js` | `apps/web/src/views/roadmap/RoadmapView.tsx`, `apps/web/src/views/roadmap/Dock.tsx` | ok |  |
| Arrastar a linha, setas ← →, scrub com marcas | `roadmap.js` | `apps/web/src/views/roadmap/Timeline.tsx`, `apps/web/src/views/roadmap/Dock.tsx` | ok |  |
| No celular: deslizar pela linha, doca com folha de detalhes, dica de gesto | `roadmap.js` | `apps/web/src/views/roadmap/Dock.tsx`, `apps/web/src/views/roadmap/Timeline.tsx` | ok |  |
| Ver a Change "fase" como campo da Change (commit recente) | `roadmap.js` | `apps/web/src/api.ts`, `apps/web/src/views/roadmap/Stage.tsx` | ok |  |

### Tela: Configuração dos harnesses (`knowledge/viewer/config.html`)

| Ação | Viewer (JS) | React | Estado | O que falta |
|---|---|---|---|---|
| Abrir o painel local de modelos por harness (sessão com token) | `config.js` | `apps/web/src/views/Config.tsx`, `apps/web/src/views/config/*` | parcial | o `kg config panel` recusa a origem do `kg serve`: falta servir o build em `/` (`config_panel.rs`, hoje só `config.html`) com a URL `/#/p/<projeto>/config?t=<token>`; hoje o painel abre `/#t=<token>`, lido como link antigo de tarefa |
| Ver abas por harness (versão, delegação, comandos, avisos, limitações) | `config.js` | `apps/web/src/views/Config.tsx`, `apps/web/src/views/config/*` | parcial | o painel recusa a origem do `kg serve` (de outra origem o navegador bloqueia): falta servir o build em `/` (`config_panel.rs`, hoje só `config.html`) com `/#/p/<projeto>/config?t=<token>` |
| Editar provedor, modelo e esforço dos 5 papéis, com perfil próprio por projeto | `config.js` | `apps/web/src/views/Config.tsx`, `apps/web/src/views/config/*` | parcial | o painel recusa a origem do `kg serve` (de outra origem o navegador bloqueia): falta servir o build em `/` (`config_panel.rs`, hoje só `config.html`) com `/#/p/<projeto>/config?t=<token>` |
| Validar combinações suportadas | `config.js` | `apps/web/src/views/Config.tsx`, `apps/web/src/views/config/*` | parcial | o painel recusa a origem do `kg serve` (de outra origem o navegador bloqueia): falta servir o build em `/` (`config_panel.rs`, hoje só `config.html`) com `/#/p/<projeto>/config?t=<token>` |
| Salvar o perfil (revisão esperada, conflito 409) | `config.js` | `apps/web/src/views/Config.tsx`, `apps/web/src/views/config/*` | parcial | o painel recusa a origem do `kg serve` (de outra origem o navegador bloqueia): falta servir o build em `/` (`config_panel.rs`, hoje só `config.html`) com `/#/p/<projeto>/config?t=<token>` |
| Ver o preview do plano (arquivos, diff, conflitos) | `config.js` | `apps/web/src/views/Config.tsx`, `apps/web/src/views/config/*` | parcial | o painel recusa a origem do `kg serve` (de outra origem o navegador bloqueia): falta servir o build em `/` (`config_panel.rs`, hoje só `config.html`) com `/#/p/<projeto>/config?t=<token>` |
| Aplicar no harness, com "substituir arquivos que não são do kg" | `config.js` | `apps/web/src/views/Config.tsx`, `apps/web/src/views/config/*` | parcial | o painel recusa a origem do `kg serve` (de outra origem o navegador bloqueia): falta servir o build em `/` (`config_panel.rs`, hoje só `config.html`) com `/#/p/<projeto>/config?t=<token>` |
| Reverter a última aplicação | `config.js` | `apps/web/src/views/Config.tsx`, `apps/web/src/views/config/*` | parcial | o painel recusa a origem do `kg serve` (de outra origem o navegador bloqueia): falta servir o build em `/` (`config_panel.rs`, hoje só `config.html`) com `/#/p/<projeto>/config?t=<token>` |
| Atualizar catálogos de modelos | `config.js` | `apps/web/src/views/Config.tsx`, `apps/web/src/views/config/*` | parcial | o painel recusa a origem do `kg serve` (de outra origem o navegador bloqueia): falta servir o build em `/` (`config_panel.rs`, hoje só `config.html`) com `/#/p/<projeto>/config?t=<token>` |

### Tela: Transversal

| Ação | Viewer (JS) | React | Estado | O que falta |
|---|---|---|---|---|
| **Celular:** navegação inferior (Início, Grafo, Explorar, Detalhes, Canvas, Tarefas, Changes) | `movel.js`, `index.html` | `apps/web/src/components/Shell.tsx`, `apps/web/src/screens.tsx` | ok |  |
| **Celular:** folhas sob demanda, uma por vez, com véu e foco | `movel.js` | `apps/web/src/layers.ts`, `apps/web/src/components/ui.tsx` | ok |  |
| **Celular:** prévia do nó selecionado com ações e botão "Detalhes" | `movel.js` | `apps/web/src/views/graph/Mobile.tsx` | ok |  |
| **Celular:** arrastar prévia e topo da folha (meia altura, cheia, fechar) | `movel.js` | `apps/web/src/components/ui.tsx`, `apps/web/src/views/graph/Mobile.tsx` | ok |  |
| **Celular:** toque longo no nó abre o menu de ações | `movel.js` | `apps/web/src/views/graph/engine.ts`, `apps/web/src/views/graph/Dialogs.tsx` | ok |  |
| **Celular:** toque tolerante (nó mais próximo; aproxima no aglomerado) | `movel.js` | `apps/web/src/views/graph/engine.ts` | ok |  |
| **Celular:** pinça para zoom no grafo | `movel.js` | `apps/web/src/views/graph/engine.ts` | ok |  |
| **Celular:** botão Voltar do aparelho fecha a folha, a busca ou o menu | `movel.js` | `apps/web/src/layers.ts`, `apps/web/src/views/graph/Dialogs.tsx` | ok |  |
| **Celular:** controles do grafo enxutos e enquadramento legível (rótulos só em hubs abaixo de 0,6) | `movel.js` | `apps/web/src/views/graph/Stage.tsx`, `apps/web/src/views/graph/engine.ts` | ok |  |
| **Celular:** áreas seguras (notch) e viewport | `index.html` | `apps/web/src/styles.css` | ok |  |
| **Celular:** paisagem (altura curta): barra inferior em linha, cabeçalho que rola com a página, folhas até o topo | `app.css` | `apps/web/src/styles.css`, `apps/web/src/styles/roadmap.css` | ok |  |
| **Celular:** janela estreita (768 a 1023 px, ex.: iPhone em paisagem de 844 px): painéis do grafo viram gavetas | `app.css` (D19) | `apps/web/src/styles/graph.css`, `apps/web/src/views/graph/state.ts` | ok |  |
| **Celular:** alvos de toque de pelo menos 44 px e textos de pelo menos 11 px em todas as telas | `app.css`, `canvas.css`, `inicio.css` | `apps/web/src/styles.css`, `apps/web/src/styles/*.css` | ok |  |
| **Celular:** paleta sobe com o teclado virtual | `movel.js`, `palette.js` | `apps/web/src/views/graph/Dialogs.tsx` | ok |  |
| **Offline e PWA:** instalar como app (manifest, ícones, tela cheia) | — (novo no port) | `apps/web/vite.config.ts` | ok |  |
| **Offline e PWA:** abrir offline com as últimas respostas da API | — (novo no port) | `apps/web/src/sw.ts` | ok |  |
| **Offline e PWA:** aviso de "sem rede" e "dados guardados" com data | — (novo no port) | `apps/web/src/offline.ts`, `apps/web/src/sw.ts`, `apps/web/src/components/Shell.tsx` | ok |  |
| **Offline e PWA:** atualizar o app sozinho | — (novo no port) | `apps/web/vite.config.ts`, `apps/web/src/sw.ts` | ok |  |
| **Tema:** escolher entre os 8 temas (grafite, forja, ultravioleta, ácido, papel, pergaminho, algodão-doce, maresia) | `temas.js`, `tema.js`, `app.js` | `apps/web/src/themes.css`, `apps/web/src/theme.ts`, `apps/web/src/components/ThemePicker.tsx` | ok |  |
| **Tema:** lembrar a escolha e aplicar em todas as telas | `temas.js` | `apps/web/src/theme.ts` | ok |  |
| **Tema:** tema próprio por canvas no leitor avulso | `leitor/app.js` | `apps/web/src/views/canvas/CanvasReader.tsx`, `apps/web/src/components/ThemePicker.tsx` | ok |  |
| **Atalhos:** Ctrl+K abre a paleta | `comandos.js` | `apps/web/src/views/GraphView.tsx`, `apps/web/src/views/graph/commands.ts` | ok |  |
| **Atalhos:** `/` vai para a busca e `?` abre a ajuda de atalhos e gestos | `comandos.js` | `apps/web/src/views/graph/commands.ts`, `apps/web/src/views/graph/Dialogs.tsx` | ok |  |
| **Atalhos:** f, i, d, p (focar, impacto, dependências, caminho) | `comandos.js` | `apps/web/src/views/graph/commands.ts` | ok |  |
| **Atalhos:** 0, +, −, c, r (zoom, ajustar, centralizar, redefinir) e l, m, `[`, `]`, u | `comandos.js` | `apps/web/src/views/graph/commands.ts` | ok |  |
| **Atalhos:** setas entre vizinhos, Enter leva ao inspector, Esc limpa a seleção | `comandos.js` | `apps/web/src/views/GraphView.tsx`, `apps/web/src/views/graph/engine.ts` | ok |  |
| **Paleta:** buscar nós (mesma busca da CLI) e canvases, com recentes | `palette.js` | `apps/web/src/views/graph/Dialogs.tsx` | ok |  |
| **Paleta:** executar ações (`>`), trocar modo, layout e lente | `palette.js`, `comandos.js` | `apps/web/src/views/graph/Dialogs.tsx`, `apps/web/src/views/graph/commands.ts` | ok |  |
| **Navegação:** menu entre Início, Grafo, Buscar, Tarefas, Changes e Roadmap | `index.html`, `inicio.html` | `apps/web/src/components/Shell.tsx`, `apps/web/src/screens.tsx` | ok |  |
| **Navegação:** links antigos (`#sel=`, `#c=`, `#t=`) abrem o grafo | `inicio.html` | `apps/web/src/router.ts`, `apps/web/src/App.tsx` | ok |  |
| **Navegação:** URL compartilhável por tela | `estado.js` | `apps/web/src/router.ts` | ok |  |
| **Multiprojeto:** listar e escolher o projeto | `home.html` | `apps/web/src/views/Lists.tsx` | ok |  |
| **Multiprojeto:** trocar de projeto pelo cabeçalho | — | `apps/web/src/components/Shell.tsx` | ok |  |
| **Multiprojeto:** servir um projeto só (`KG_PROJETO`: raiz é o início do projeto) | `servidor.py` | — | falta | o `kg serve` atende todos os projetos; não há modo de um projeto só como o `KG_PROJETO` do `servidor.py` (hoje `KG_PROJETO` só escolhe o projeto da CLI) |
| **Idioma:** textos da interface em português | todas as telas | `apps/web/src/i18n.ts` | ok |  |
| **Acessibilidade:** anúncios a leitores de tela (`aria-live`) e ir ao conteúdo | `ui.js`, páginas | `apps/web/src/components/ui.tsx`, `apps/web/src/components/Shell.tsx` | ok |  |

### Rotas HTTP

| Rota | Usada por | Python | Rust | Estado | O que falta |
|---|---|---|---|---|---|
| `GET /projetos.json` | Projetos (`home.html`) | `servidor.py` `resumo_projetos` | `/projetos.json`, `/live/projetos.json`, `GET /api/projects` | ok | |
| `GET /`, `/projetos/`, `/<p>/`, `*.html` | navegador | páginas montadas com o nome do projeto | SPA React via `ServeDir` e `index.html` de fallback; viewer antigo em `/live/<p>/*.html` | ok | o React usa hash routing; páginas `.html` antigas só existem em `/live/` |
| `GET /<p>/inicio.json` | Início | `inicio.painel` | `/live/<p>/inicio.json`, `GET /api/projects/{p}/home` | ok | |
| `GET /<p>/diario.json?desde&ate&dominio&tarefa&por&natureza&operacao` | modo Mudanças, Início | `diario.consultar` | `routes/journal.rs` em `/live/<p>/diario.json` | ok | |
| `GET /<p>/tarefas.json` | Tarefas, Início | `relatorio_tarefa.listar` | `/live/<p>/tarefas.json`, `GET /api/projects/{p}/tasks` | ok | |
| `GET /<p>/tarefa/<id>.json` | Tarefas | `relatorio_tarefa.montar` | `/live/<p>/tarefa/<id>.json`, `GET /api/projects/{p}/tasks/{id}` | ok | |
| `GET /<p>/tarefa/<id>.md?base=` | Copiar Markdown | `relatorio_tarefa.markdown` | `/live/<p>/tarefa/<id>.md`, `GET /api/projects/{p}/tasks/{id}.md`; `kg_engine::task_report::markdown` pública | ok | |
| `GET /<p>/fonte.json?item&indice` | fontes do inspector e do canvas | `fonte_previa.previa` (só loopback, `KG_FONTES_REMOTAS`) | `/live/<p>/fonte.json`, `GET /api/projects/{p}/source`; caminho contido e segredos mascarados | ok | |
| `GET /<p>/graph.json` | Grafo, leitor | `graph.json` do disco | `/live/<p>/graph.json` e `/api/projects/{p}/graph` | ok | |
| `GET /<p>/schema.json` | Grafo, leitor | `schema.json` | `/live/<p>/schema.json` e `/api/projects/{p}/schema` | ok | |
| `GET /<p>/canvas/indice.json` | galeria, inspector, trilhas | `canvas.listar` | `routes/canvas.rs` (derivado do banco) | ok | |
| `GET /<p>/canvas/textos.json` | busca | `servico.textos_canvases` | `routes/canvas.rs` | ok | |
| `GET /<p>/canvas/<id>.json` | leitor, Changes | arquivo do canvas | `routes/canvas.rs` (documento `legacy/canvas`) | ok | |
| `GET /<p>/canvas/<id>.md?escopo&secao&base` | exportar Markdown | `canvas_markdown` | `/live/<p>/canvas/<id>.md`, `GET /api/projects/{p}/canvas/{id}.md`; `scope`/`section` e aliases legados | ok | |
| `GET /<p>/canvas/<id>/diff.json?de&para` | diferenças entre revisões | `canvas_diff` | `routes/canvas.rs` (`kg_core::canvas_diff`) | ok | |
| `GET /<p>/canvas/<id>/revisoes.json` | seletor de revisões | lista de revisões | `routes/canvas.rs` | ok | |
| `GET /<p>/canvas/<id>/revisao/<n>.json` | revisão guardada | arquivo de revisão | `routes/canvas.rs` | ok | |
| `GET /<p>/roadmap.json` | Roadmap | `roadmap.painel` | `/live/<p>/roadmap.json`, `GET /api/projects/{p}/roadmap` | ok | |
| `GET /<p>/changes/indice.json` | Changes | `servico.listar` | `/live/<p>/changes/indice.json`, `GET /api/projects/{p}/changes` | ok | |
| `GET /<p>/changes/<id>.json?revisao` | Change | `servico.visao` | `/live/<p>/changes/<id>.json`, `GET /api/projects/{p}/changes/{id}` (`revision`/`revisao`) | ok | |
| `GET /<p>/changes/<id>/diff.json?de&para` | comparar revisões | `servico.diff` | `/live/<p>/changes/<id>/diff.json`, `GET /api/projects/{p}/changes/{id}/diff` (`from`/`to`, `de`/`para`) | ok | |
| `GET /<p>/specs/indice.json` | specs vigentes | `servico.spec_listar` | `/live/<p>/specs/indice.json`, `GET /api/projects/{p}/specs` | ok | |
| `GET /<p>/specs/<cap>.json` | spec | `servico.spec_obter` | `/live/<p>/specs/<cap>.json`, `GET /api/projects/{p}/specs/{cap}` (capacidade hierárquica; `requirement`/`requisito`) | ok | |
| Arquivos estáticos do viewer (`*.js`, `*.css`, `vendor/`) | viewer antigo | `SimpleHTTPRequestHandler` | `routes/viewer.rs` em `/live/<p>/` e `/snapshot/<p>/` | ok | rotas de dados legadas atendidas por `/live/` |
| `POST/PUT/DELETE/PATCH` | — | 405 "visualizador somente leitura" | só `GET` e `HEAD` (CORS só loopback e Tauri, `Host` conferido, `KG_ALLOWED_HOSTS`) | ok | |
| `GET /api/health` | React | — (novo) | `routes/api.rs` | ok | |
| `GET /api/projects`, `GET /api/projects/{p}` | React | — (novo) | `routes/api.rs` | ok | |
| `GET /api/projects/{p}/schema` e `/graph` | React | — (novo) | `routes/api.rs` | ok | |
| `GET /api/projects/{p}/nodes/{id}` e `/neighbors?depth` | React (sem uso nas telas) | — (novo) | `routes/api.rs` | ok | |
| `GET /api/projects/{p}/search?q&limit&types&tags&domains&obsolete&mode&natures&repos&statuses&authors&task` | Busca | `busca.py` no navegador (corpus de `textos.json`) | `routes/api.rs` | ok | |
| `GET /api/projects/{p}/pending` | Revisão, Home | — (novo; `kg pendentes`) | `routes/api.rs` | ok | |
| `GET /api/projects/{p}/journal?limit&since&until` | Home, Diário | — (novo) | `routes/api.rs` | ok | |
| `GET /api/projects/{p}/documents?kind` e `/document?kind&id` | Canvases, Changes (React) | — (novo) | `routes/api.rs` | ok | |
| Painel de configuração: `GET /`, `/config.js`, `/config.css`, `GET /api/ping` | painel `kg config` | `harness/painel.py` | `config_panel.rs` | ok | iniciado por `kg config panel`; `kg config open` e `kg_config_open` o reaproveitam |
| Painel de configuração: `GET /api/estado?atualizar=1` | painel | `harness/painel.py` | `config_panel.rs` + `panel::state` (token e `Host` conferidos) | ok | |
| Painel de configuração: `POST /api/validar`, `salvar`, `preview`, `aplicar`, `reverter` | painel | `harness/painel.py` | `config_panel.rs` + `panel::action` (token, `Host`, `Origin`, JSON e 64 KiB conferidos) | ok | |

### Desktop (Tauri) e site estático

| Ação | Referência | Port | Estado | O que falta |
|---|---|---|---|---|
| Abrir o kg numa janela desktop com a UI React | — (novo no port, DIRETRIZES) | `apps/desktop/src-tauri` | falta | `lib.rs` tem 1 linha vazia e `Cargo.toml` não declara `tauri`; sem `tauri.conf.json`, comandos, janela nem build |
| Servidor embutido ou sidecar para a janela | — (novo) | `crates/kg-server/src/security.rs` | parcial | CORS e `Host` já aceitam `tauri://localhost` e `tauri.localhost`; falta iniciar o servidor a partir do app |
| Gerar o snapshot estático multiprojeto (`viewer/dist`, um subdiretório por projeto) | `viewer/build.sh` | `viewer/build.sh` (cópia) | parcial | o script já roda com a CLI Rust (`kg canvas listar|textos --json`); o build ainda não cobre o app React |
| Publicar o snapshot no Cloudflare (Wrangler Static Assets) | `viewer/wrangler.toml`, `viewer/README.md` | `viewer/wrangler.toml` (cópia) | falta | sem build do React com dados estáticos; hoje publicaria o viewer antigo |
| Ver o snapshot da importação em modo só leitura (`/snapshot/<p>/`) | — (novo) | `crates/kg-server/src/routes/live.rs` | parcial | serve o viewer antigo com os dados importados; não é o React |
| Servir o app web construído (`apps/web/dist`) pelo `kg serve` | — (novo) | `crates/kg-cli/src/commands/serve.rs` | ok | `--web` ou `KG_WEB_DIR`, com fallback de SPA |
| Acessar de fora por túnel (celular) | `servidor.py` (`--host`) | `crates/kg-server/src/security.rs` | ok | `KG_ALLOWED_HOSTS` e `Host` conferido |
| Escutar em todas as interfaces por padrão (`0.0.0.0:8765`) | `servidor.py` | `crates/kg-cli/src/commands/serve.rs` | parcial | padrão `127.0.0.1:7420`; `--addr` ou `KG_ADDR` trocam |

