//! Compatibilidade com o servidor em Python: os nomes antigos das ferramentas e dos argumentos,
//! em português, valem como apelidos dos nomes em inglês. Os apelidos não aparecem em
//! `tools/list`; esta é a única tabela deles.

use serde_json::{Map, Value};

/// Nome antigo (português) → nome atual (inglês) de cada ferramenta renomeada.
const TOOLS: &[(&str, &str)] = &[
    ("kg_projetos", "kg_projects"),
    ("kg_contexto", "kg_context"),
    ("kg_buscar", "kg_search"),
    ("kg_mostrar", "kg_show"),
    ("kg_vizinhos", "kg_neighbors"),
    ("kg_pendentes", "kg_pending"),
    ("kg_sobre_arquivo", "kg_about_file"),
    ("kg_medicoes", "kg_measurements"),
    ("kg_mudancas", "kg_changes"),
    ("kg_sessao", "kg_session"),
    ("kg_saude", "kg_health"),
    ("kg_adicionar_no", "kg_add_node"),
    ("kg_atualizar_no", "kg_update_node"),
    ("kg_ligar", "kg_link"),
    ("kg_revalidar", "kg_revalidate"),
    ("kg_registrar", "kg_record"),
    ("kg_nada_a_registrar", "kg_nothing_to_record"),
    ("kg_metricas", "kg_metrics"),
    ("kg_medir", "kg_measure"),
    ("kg_fundir", "kg_merge"),
    ("kg_retipar", "kg_retype"),
    ("kg_sinonimos", "kg_synonyms"),
    ("kg_manutencao", "kg_maintenance"),
    ("kg_extrair", "kg_extract"),
    ("kg_util", "kg_useful"),
    ("kg_tarefa_dossie", "kg_task_dossier"),
    ("kg_tarefa_vincular", "kg_task_link"),
    ("kg_tarefa_relatorio", "kg_task_report"),
    ("kg_tarefa_encerrar", "kg_task_close"),
    ("canvas_criar", "canvas_create"),
    ("canvas_obter", "canvas_get"),
    ("canvas_atualizar", "canvas_update"),
    ("canvas_listar", "canvas_list"),
    ("canvas_buscar", "canvas_search"),
    ("canvas_remover", "canvas_remove"),
    ("canvas_validar", "canvas_validate"),
    ("canvas_gerar", "canvas_generate"),
    ("canvas_exportar", "canvas_export"),
    ("canvas_abrir", "canvas_open"),
    ("kg_spec_listar", "kg_spec_list"),
    ("kg_spec_obter", "kg_spec_get"),
    ("kg_change_listar", "kg_change_list"),
    ("kg_change_obter", "kg_change_get"),
    ("kg_change_criar", "kg_change_create"),
    ("kg_change_revisar", "kg_change_revise"),
    ("kg_change_publicar_canvas", "kg_change_publish_canvas"),
    ("kg_change_validar", "kg_change_validate"),
    ("kg_change_simular", "kg_change_simulate"),
    ("kg_change_impacto", "kg_change_impact"),
    ("kg_change_conflitos", "kg_change_conflicts"),
    ("kg_change_resolver", "kg_change_resolve"),
    ("kg_change_propor", "kg_change_propose"),
    ("kg_change_aprovar", "kg_change_approve"),
    ("kg_change_iniciar", "kg_change_start"),
    ("kg_change_tarefa", "kg_change_task"),
    ("kg_change_fase", "kg_change_phase"),
    ("kg_change_classificar", "kg_change_classify"),
    ("kg_change_evidencia", "kg_change_evidence"),
    ("kg_change_conformidade", "kg_change_conformance"),
    ("kg_change_verificar", "kg_change_verify"),
    ("kg_change_arquivar", "kg_change_archive"),
    ("kg_change_cancelar", "kg_change_cancel"),
    ("kg_change_abrir", "kg_change_open"),
    ("kg_orquestrar_plano", "kg_orchestrate_plan"),
    ("kg_orquestrar_despachar", "kg_orchestrate_dispatch"),
    ("kg_orquestrar_resultado", "kg_orchestrate_result"),
    ("kg_orquestrar_retomar", "kg_orchestrate_resume"),
    ("kg_orquestrar_reconciliar", "kg_orchestrate_reconcile"),
    ("kg_config_abrir", "kg_config_open"),
    ("kg_config_mostrar", "kg_config_show"),
    ("kg_migrar_openspec", "kg_migrate_openspec"),
    ("kg_migrar_situacao", "kg_migrate_status"),
];

/// Argumentos antigos → atuais, para qualquer ferramenta. As exceções estão em [`arg_for`].
const ARGS: &[(&str, &str)] = &[
    ("projeto", "project"),
    ("por", "by"),
    ("nota", "note"),
    ("tarefa", "task"),
    ("sessao", "session"),
    ("segredo_confirmado", "secretConfirmed"),
    ("campos", "fields"),
    ("formato", "format"),
    ("max_caracteres", "maxChars"),
    ("se_diferente_de", "ifNoneMatch"),
    ("limite", "limit"),
    ("incluir_obsoletos", "includeObsolete"),
    ("consulta", "query"),
    ("arquivos", "files"),
    ("orcamento", "budget"),
    ("caminho", "path"),
    ("linhas", "lines"),
    ("profundidade", "depth"),
    ("relacao", "relation"),
    ("proximidade_min", "minProximity"),
    ("janela_dias", "windowDays"),
    ("revisao", "revision"),
    ("simular", "simulate"),
    ("fontes", "sources"),
    ("nos", "nodes"),
    ("no", "node"),
    ("apelidos", "aliases"),
    ("remover_tags", "removeTags"),
    ("remover_apelidos", "removeAliases"),
    ("remover_fontes", "removeSources"),
    ("titulo", "title"),
    ("resumo", "summary"),
    ("detalhes", "details"),
    ("dominio", "domain"),
    ("distinto_de", "distinctFrom"),
    ("tipo", "type"),
    ("origem", "from"),
    ("destino", "to"),
    ("descricao", "description"),
    ("proximidade", "proximity"),
    ("resultado", "result"),
    ("operacoes", "operations"),
    ("absorver", "absorb"),
    ("manter", "keep"),
    ("metrica", "metric"),
    ("valor", "value"),
    ("em", "at"),
    ("ambiente", "environment"),
    ("alvo", "target"),
    ("condicoes", "conditions"),
    ("unidade", "unit"),
    ("fonte", "source"),
    ("acao", "action"),
    ("grupo", "group"),
    ("nome", "name"),
    ("sentido", "direction"),
    ("documento", "document"),
    ("revisar", "review"),
    ("estrito", "strict"),
    ("de", "from"),
    ("para", "to"),
    ("gerador", "generator"),
    ("prefixo", "prefix"),
    ("cartoes", "cards"),
    ("colunas", "columns"),
    ("grafico", "chart"),
    ("procedencia", "provenance"),
    ("secao", "section"),
    ("base_url", "baseUrl"),
    ("motivo", "reason"),
    ("estado", "state"),
    ("capacidade", "capability"),
    ("requisito", "requirement"),
    ("contrato", "contract"),
    ("classificacoes", "classifications"),
    ("resolvido", "resolved"),
    ("narrativa", "narrative"),
    ("conflito", "conflict"),
    ("precedente", "precedent"),
    ("justificativa", "justification"),
    ("resolucoes", "resolutions"),
    ("aprovadoPor", "approvedBy"),
    ("confirmacao", "confirmation"),
    ("evidencia", "evidence"),
    ("evidencias", "evidences"),
    ("fase", "phase"),
    ("nivel", "level"),
    ("registrar", "record"),
    ("minutos", "minutes"),
    ("causa", "cause"),
    ("configuracaoEfetiva", "effectiveConfiguration"),
    ("aceitarDivergencia", "acceptDivergence"),
    ("assumir", "assume"),
    ("decisao", "decision"),
    ("observado", "observed"),
    ("sinteses", "syntheses"),
    ("remover", "remove"),
    ("desde", "since"),
    ("ate", "until"),
    ("natureza", "natures"),
    ("operacao", "operations"),
    ("alvos", "targets"),
    ("inferir_dominios", "inferDomains"),
    ("inferir_fases", "inferPhases"),
    ("duplicatas", "findDuplicates"),
    ("sinonimos", "synonyms"),
    ("aplicar", "apply"),
    ("limiar", "threshold"),
    ("avaliacao", "rating"),
    ("navegador", "browser"),
    ("porta", "port"),
    ("foco", "focus"),
    ("perfil", "profile"),
    ("ilhado_permitido", "isolatedAllowed"),
];

/// A ferramenta em inglês que atende `name` (o próprio nome quando não é um apelido).
pub fn tool_name(name: &str) -> &str {
    TOOLS
        .iter()
        .find(|(old, _)| *old == name)
        .map_or(name, |(_, new)| new)
}

/// O nome atual do argumento antigo `key` na ferramenta `tool`; `None` quando não é um apelido.
fn arg_for(tool: &str, key: &str) -> Option<&'static str> {
    Some(match (tool, key) {
        // a tarefa é o `id` nas ferramentas de tarefa e o `taskId` nas de Change e orquestração
        (t, "tarefa") if t.starts_with("kg_task_") => "id",
        (
            "kg_change_task" | "kg_change_classify" | "kg_orchestrate_dispatch"
            | "kg_orchestrate_result" | "kg_orchestrate_reconcile",
            "tarefa",
        ) => "taskId",
        ("kg_session", "id") => "session",
        ("kg_search", "tag") => "tags",
        ("kg_search", "repo") => "repos",
        ("kg_search", "status") => "statuses",
        ("kg_search", "dominio") => "domains",
        ("kg_search", "tipo") => "types",
        ("kg_search", "por") => "authors",
        ("kg_search", "natureza") => "natures",
        ("kg_changes", "dominio") => "domains",
        ("kg_changes", "tarefa") => "tasks",
        ("kg_measurements", "ambiente") => "environments",
        ("kg_change_get", "secao") => "sections",
        ("kg_change_get", "itens") => "items",
        ("kg_update_node", "sem_dominio") => "removeDomain",
        ("kg_add_node", "sem_dominio") => "noDomain",
        ("kg_retype", "tipo") => "newType",
        ("canvas_generate", "linhas") => "rows",
        ("kg_migrate_openspec", "origem") => "source",
        ("kg_extract", "repo") => "repos",
        _ => return ARGS.iter().find(|(old, _)| *old == key).map(|(_, new)| *new),
    })
}

/// Valores antigos de enums → atuais, por argumento já traduzido.
fn value_for(key: &str, value: &str) -> Option<&'static str> {
    Some(match (key, value) {
        ("result", "inalterado") => "unchanged",
        ("result", "alterado") => "changed",
        ("result", "invalido") => "invalid",
        ("action", "listar") => "list",
        ("action", "adicionar") => "add",
        ("action", "remover") => "remove",
        ("direction", "menor-melhor") => "lower-better",
        ("direction", "maior-melhor") => "higher-better",
        ("mode", "lexico") => "lexical",
        ("mode", "hibrido") => "hybrid",
        ("format", "completo") => "full",
        ("format", "compacto") => "compact",
        ("rating", "util") => "useful",
        ("rating", "inutil") => "useless",
        ("rating", "enganoso") => "misleading",
        ("op", "criar_no") => "create_node",
        ("op", "atualizar_no") => "update_node",
        ("op", "ligar") => "link",
        ("op", "revalidar") => "revalidate",
        _ => return None,
    })
}

fn translate_object(tool: &str, object: &Map<String, Value>) -> Map<String, Value> {
    let mut out = Map::new();
    // as chaves já em inglês têm precedência sobre as traduzidas
    for (key, value) in object {
        if arg_for(tool, key).is_none() {
            out.insert(key.clone(), value.clone());
        }
    }
    for (key, value) in object {
        if let Some(new) = arg_for(tool, key)
            && !out.contains_key(new)
        {
            out.insert(new.to_string(), value.clone());
        }
    }
    for (key, value) in out.iter_mut() {
        if let Some(text) = value.as_str()
            && let Some(new) = value_for(key, text)
        {
            *value = Value::String(new.to_string());
        }
    }
    out
}

/// Os argumentos de `tool` (já com o nome atual) com as chaves e os valores antigos traduzidos.
/// Argumentos que não são apelidos passam intactos.
pub fn translate_args(tool: &str, args: &Value) -> Value {
    let Some(object) = args.as_object() else {
        return args.clone();
    };
    let mut out = translate_object(tool, object);
    match tool {
        "kg_task_link" => {
            if let Some(Value::Object(remove)) = out.get("remove") {
                let renamed = translate_object(tool, remove);
                out.insert("remove".into(), Value::Object(renamed));
            }
        }
        "kg_record" => {
            if let Some(Value::Array(operations)) = out.get_mut("operations") {
                for item in operations.iter_mut() {
                    if let Some(op) = item.as_object() {
                        *item = Value::Object(translate_object("kg_record", op));
                    }
                }
            }
        }
        _ => {}
    }
    Value::Object(out)
}
