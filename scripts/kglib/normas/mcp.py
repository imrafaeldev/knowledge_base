"""Ferramentas MCP do domínio normativo (kg_spec_*, kg_change_*, kg_orquestrar_*, kg_config_*, kg_migrar_*)."""

from pathlib import Path

from . import cutover, importacao, repo, servico
from .. import ErroKG
from .. import armazenamento, autoria
from ..harness import HARNESSES, adaptadores, config, painel

S = {"type": "string"}
I = {"type": "integer"}
B = {"type": "boolean"}
O = {"type": "object"}
LS = {"type": "array", "items": {"type": "string"}}
H = {"type": "string", "enum": list(HARNESSES)}
POR = {"por": {"type": "string", "description": "quem escreve (padrão: $KG_AGENTE do servidor)"}}
CONF = {"segredo_confirmado": {"type": "boolean", "description": "só com sim explícito do cliente a ESTE segredo"}}
HUMANO = {"aprovadoPor": {"type": "string", "description": "nome da PESSOA que decidiu (nunca um agente)"},
          "confirmacao": {"type": "string", "description": "a resposta dela, copiada da conversa"}}
REV = {"revisao": {"type": "integer", "description": "revisão normativa esperada (a atual)"}}


def _obj(props, obrig=()):
    return {"type": "object", "properties": props, "required": list(obrig), "additionalProperties": False}


def _raiz():
    raiz = armazenamento.raiz_workspace()
    armazenamento.carregar_schema(raiz)  # projeto inexistente falha com diagnóstico, como nas demais ferramentas
    return raiz


def _ler(fn):
    return lambda p: fn(_raiz(), dict(p))


def _escrever(fn):
    return lambda p: fn(_raiz(), dict(p, por=autoria.autor(p.get("por")), sessao=autoria.sessao_atual()))


def _abrir(p):
    """Garante o visualizador (só leitura) e devolve a URL da Change."""
    from .. import mcp

    raiz = _raiz()
    projeto = armazenamento.nome_projeto(raiz)
    cid = p.get("id")
    if cid:
        repo.conferir_id(cid)
    portas = [int(p["porta"])] if p.get("porta") else [8765, *range(8788, 8796)]
    for porta in portas:  # sem porta pedida, pula as que já servem outra coisa (ou outro projeto)
        try:
            base, iniciado = mcp.garantir_visualizador(porta, raiz, f"{projeto}/changes/indice.json", cid)
            break
        except ErroKG:
            if porta == portas[-1]:
                raise
    return {"url": f"{base}{projeto}/changes.html" + (f"#m={cid}" if cid else ""), "servidorIniciado": bool(iniciado),
            "pid": iniciado}


def _config_abrir(p):
    raiz = armazenamento.raiz_workspace()
    return painel.abrir(armazenamento.nome_projeto(raiz), raiz, navegador=p.get("navegador", True) is not False)


def _config_mostrar(p):
    raiz = armazenamento.raiz_workspace()
    saida = config.mostrar(armazenamento.nome_projeto(raiz))
    if p.get("harness"):
        saida["situacao"] = [adaptadores.situacao(p["harness"], e, raiz) for e in ("usuario", "projeto")]
    return saida


def _migrar(p):
    raiz = _raiz()
    origem = (raiz / (p.get("origem") or "openspec")).resolve()
    if origem != raiz.resolve() and raiz.resolve() not in origem.parents:
        from . import ErroNorma
        raise ErroNorma("ORIGEM_INVALIDA", "pelo MCP a origem precisa ficar dentro do workspace", "origem")
    if p.get("aplicar"):
        r = importacao.aplicar(raiz, origem, p.get("resolucoes"), autoria.autor(p.get("por")), autoria.sessao_atual())
    else:
        r = importacao.simular(raiz, origem, p.get("resolucoes"))
    limite = int(p.get("limite") or 40)
    # o relatório completo fica em importacao/relatorios/; aqui vai uma amostra com as contagens
    return {**{k: r[k] for k in r if k not in ("lacunas", "arquivos", "acoes")}, "totalLacunas": len(r["lacunas"]),
            "totalAcoes": len(r["acoes"]), "lacunas": r["lacunas"][:limite], "acoes": r["acoes"][:limite]}


_ID = {"id": {"type": "string", "description": "id da Change"}}
_TAREFA = {"tarefa": {"type": "string", "description": "id da tarefa na Change"}}
EVIDENCIA = {
    "type": "object",
    "description": "prova de UM cenário. teste: comando, ambiente, resultado e fontes (ou commit). inspecao: "
                   "justificativa, ambiente, resultado e fontes. excecao: justificativa e aprovação humana. O que não "
                   "foi executado não é evidência.",
    "properties": {
        "cenario": {"type": "string", "description": "<capacidade>#<requisito>#<cenario>, desta revisão"},
        "tipo": {"type": "string", "enum": ["teste", "inspecao", "excecao"]},
        "resultado": {"type": "string", "enum": ["aprovado", "falhou"]},
        "ambiente": {"type": "string", "description": "ex.: local, ci"},
        "comando": S, "saida": S, "justificativa": S, "commit": S, "tarefa": S, **HUMANO,
        "fontes": {"type": "array", "items": {"type": "string"}, "description":
                   "arquivos existentes: caminho relativo ao workspace (app/x.py), codigo:<repo>:<caminho>[:N-M] ou "
                   "doc:<caminho>"},
    },
    "required": ["cenario", "tipo"],
}
EVIDENCIAS = {"type": "array", "items": EVIDENCIA}

FERRAMENTAS = [
    ("kg_spec_listar", "Especificações vigentes do projeto (o que o produto DEVE fazer): capacidades, requisitos e quem é "
     "a autoridade (kg ou OpenSpec).", _obj({}), _ler(servico.spec_listar)),
    ("kg_spec_obter", "Spec vigente de uma capacidade, ou um requisito com histórico e rastreio. formato=toon é compacto.",
     _obj({"capacidade": S, "requisito": S, "formato": {"type": "string", "enum": ["json", "toon"]}}, ["capacidade"]),
     _ler(servico.spec_obter)),
    ("kg_change_listar", "Changes do projeto com estado, revisão, progresso, apresentação e conflitos.",
     _obj({"estado": LS}), _ler(servico.listar)),
    ("kg_change_obter", "Lê uma Change: inteira, por 'secao' (objetivo, deltas, tarefas, progresso, evidencias...) ou "
     "por 'itens' (delta:<id>, requisito:<cap>#<req>, cenario:<ref>, tarefa:<id>, decisao:<id>). formato=toon devolve "
     "o contrato compacto; 'revisao' lê o histórico.",
     _obj({**_ID, "secao": LS, "itens": LS, "revisao": I, "formato": {"type": "string", "enum": ["json", "toon"]}},
          ["id"]), _ler(servico.obter)),
    ("kg_change_criar", "Cria uma Change. contrato (TOON ou JSON): {id, titulo, motivacao?, objetivo, escopo[], "
     "naoObjetivos[], design, dependencias?[], fase?: {id, nome?} (guardada no estado, fora do hash), "
     "decisoes[{id, titulo, texto}], deltas[{id, capacidade, operacao: "
     "adicionar|modificar|remover|renomear, requisito, nome?, novoNome?, motivo?, conteudo?: {enunciado com "
     "SHALL|MUST|DEVE, cenarios[{id, nome, passos[\"WHEN ...\", \"THEN ...\"]}], nos?, fontes?, depende?}}], "
     "tarefas[{id, titulo, descricao?, obrigatoria?, depende?[], escopo?[], cenarios?[], criterios?[]}]}. "
     "'classificacoes' = {tarefa: {criterios 0-3 ou nivel, justificativa}}. O canvas é gerado junto; erros trazem "
     "codigo, caminho e dica.",
     _obj({"contrato": {"anyOf": [S, O]}, "classificacoes": O, "canvas": O, "simular": B, **POR, **CONF},
          ["contrato"]), _escrever(servico.criar)),
    ("kg_change_revisar", "Publica nova revisão do contrato a partir da revisão atual (conflito devolve o diff). Mudança "
     "semântica invalida aprovação e verificação.",
     _obj({**_ID, **REV, "contrato": {"anyOf": [S, O]}, "classificacoes": O, "canvas": O, "nota": S, **POR, **CONF},
          ["id", "revisao", "contrato"]), _escrever(servico.revisar)),
    ("kg_change_canvas", "Canvas publicado (referências) ou com resolvido=true (conteúdo vindo do contrato).",
     _obj({**_ID, "revisao": I, "resolvido": B}, ["id"]), _ler(servico.canvas)),
    ("kg_change_publicar_canvas", "Publica a apresentação da revisão atual: 'narrativa' (blocos explicativos), um "
     "'canvas' próprio, ou nada para regenerar. Substituir um canvas atual exige 'canvasBase'. Não muda a semântica.",
     _obj({**_ID, **REV, "canvas": O, "narrativa": {"type": "array", "items": O}, "canvasBase": S, **POR, **CONF},
          ["id", "revisao"]), _escrever(servico.publicar_canvas)),
    ("kg_change_diff", "Diferenças semânticas entre revisões de uma Change.",
     _obj({**_ID, "de": I, "para": I}, ["id"]), _ler(servico.diff)),
    ("kg_change_validar", "O que falta para propor ou aprovar: problemas com caminho, conflitos e apresentação.",
     _obj(_ID, ["id"]), _ler(servico.validar)),
    ("kg_change_simular", "Como as specs ficariam se a Change fosse arquivada agora (não grava).",
     _obj(_ID, ["id"]), _ler(servico.simular)),
    ("kg_change_impacto", "Impacto da revisão: entidades com caminho e grau (direto, transitivo, inferido, desconhecido), "
     "arquivos e lacunas.", _obj({**_ID, "profundidade": I}, ["id"]), _ler(servico.impacto_de)),
    ("kg_change_conflitos", "Conflitos com a baseline e entre Changes ativas; 'bloqueia' impede avançar.",
     _obj(_ID, ["id"]), _ler(servico.conflitos)),
    ("kg_change_resolver", "Resolve um conflito entre Changes dizendo qual segue primeiro (com justificativa e ator).",
     _obj({**_ID, "conflito": S, "precedente": S, "justificativa": S, **HUMANO, **POR, **CONF},
          ["id", "conflito", "precedente", "justificativa"]), _escrever(servico.resolver_conflito)),
    ("kg_change_rebase", "Rebase explícito: resolucoes = {delta: {acao: manter|substituir|descartar, justificativa, "
     "delta?}} para cada delta divergente. Exige nova aprovação.",
     _obj({**_ID, **REV, "resolucoes": O, "canvas": O, **POR, **CONF}, ["id", "revisao", "resolucoes"]),
     _escrever(servico.rebase)),
    ("kg_change_propor", "Passa a 'proposta' quando o contrato, a classificação e o canvas estão completos.",
     _obj({**_ID, **REV, **POR}, ["id", "revisao"]), _escrever(servico.propor)),
    ("kg_change_aprovar", "Registra a aprovação HUMANA da revisão, obtida na conversa. Só chame depois de um sim claro "
     "da pessoa; o agente não aprova.",
     _obj({**_ID, **REV, **HUMANO, **POR, **CONF}, ["id", "revisao", "aprovadoPor", "confirmacao"]),
     _escrever(servico.aprovar)),
    ("kg_change_iniciar", "Inicia a implementação da revisão aprovada (exige dependências arquivadas e sem conflito).",
     _obj({**_ID, **REV, **POR}, ["id", "revisao"]), _escrever(servico.iniciar)),
    ("kg_change_tarefa", "Progresso de uma tarefa (não muda a revisão).",
     _obj({**_ID, **_TAREFA, "status": {"type": "string", "enum": ["pendente", "em-andamento", "concluida",
                                                                    "bloqueada", "falhou"]},
           **REV, "nota": S, **POR, **CONF}, ["id", "tarefa", "status", "revisao"]),
     _escrever(servico.tarefa)),
    ("kg_change_fase", "Define a fase de planejamento da Change ({id: 'F2', nome?}; null remove), em qualquer estado. "
     "Não cria revisão nem invalida a aprovação.",
     _obj({**_ID, "fase": {"type": ["object", "null"], "properties": {"id": S, "nome": S}, "required": ["id"],
                           "additionalProperties": False}, **POR}, ["id", "fase"]), _escrever(servico.fase)),
    ("kg_change_classificar", "Muda o nível de uma tarefa antes da execução, com motivo; com aprovadoPor é override do "
     "usuário.", _obj({**_ID, **_TAREFA, "nivel": {"type": "string",
                                                   "enum": ["simples", "medio", "alto", "complexo"]},
                       "motivo": S, **REV, **HUMANO, **POR, **CONF},
                      ["id", "tarefa", "nivel", "motivo", "revisao"]), _escrever(servico.classificar)),
    ("kg_change_evidencia", "Registra a evidência de um cenário (teste exige comando e fonte ou commit; inspeção exige "
     "fontes e justificativa; exceção exige aprovação humana). Para o kg rodar o teste, use a CLI "
     "(kg change evidencia --executar).",
     _obj({**_ID, **REV, "evidencia": EVIDENCIA, **POR, **CONF}, ["id", "revisao", "evidencia"]),
     _escrever(servico.evidencia)),
    ("kg_change_conformidade", "Matriz cenário → evidência: aprovado, falhou, nao-verificado ou desatualizado.",
     _obj(_ID, ["id"]), _ler(servico.conformidade_de)),
    ("kg_change_verificar", "Marca a Change como verificada só se todo cenário obrigatório estiver comprovado.",
     _obj({**_ID, **REV, **POR}, ["id", "revisao"]), _escrever(servico.verificar)),
    ("kg_change_arquivar", "Consolida os deltas nas specs numa transação; repetir é seguro.",
     _obj({**_ID, **REV, **POR}, ["id", "revisao"]), _escrever(servico.arquivar)),
    ("kg_change_cancelar", "Cancela a Change preservando o histórico.",
     _obj({**_ID, "motivo": S, **POR, **CONF}, ["id", "motivo"]), _escrever(servico.cancelar)),
    ("kg_change_abrir", "Garante o visualizador local e devolve a URL da Change (antes/depois, cenários, tarefas, "
     "impacto e evidências).", _obj({**_ID, "porta": I}), _abrir),
    ("kg_drift", "Divergências entre as specs vigentes e as fontes ligadas; registrar=true guarda o relatório. Nunca "
     "altera requisitos.", _obj({"registrar": B, **POR}), _escrever(servico.drift)),
    ("kg_orquestrar_plano", "Tarefas prontas para delegar neste harness (DAG, escopo, paralelismo e perfil) e por que as "
     "outras estão bloqueadas.", _obj({**_ID, "harness": H, "projeto": S}, ["id", "harness"]), _ler(servico.plano)),
    ("kg_orquestrar_despachar", "Abre o lease de uma tarefa pronta e devolve o pacote de contexto e como delegar.",
     _obj({**_ID, **_TAREFA, "harness": H, **REV, "minutos": I, **POR}, ["id", "tarefa", "harness", "revisao"]),
     _escrever(servico.despachar)),
    ("kg_orquestrar_resultado", "Fim de uma tentativa: resultado, causa, evidências, resumo e configuracaoEfetiva "
     "{modelo, esforco, fonte} SOMENTE de um metadado que o harness mostrou (sessão, uso por modelo); o perfil pedido "
     "ou o relato do próprio agente não servem: nesse caso envie null.",
     _obj({**_ID, **_TAREFA, "lease": S, "resultado": {"type": "string",
                                                      "enum": ["concluida", "falhou", "bloqueada"]},
           "causa": {"type": "string", "enum": ["complexidade", "configuracao", "teste", "ambiente", "outro"]},
           "configuracaoEfetiva": {"anyOf": [O, {"type": "null"}]}, "evidencias": EVIDENCIAS,
           "resumo": S, "aceitarDivergencia": O, **POR, **CONF},
          ["id", "tarefa", "lease", "resultado"]), _escrever(servico.resultado)),
    ("kg_orquestrar_retomar", "Retomada: marca despachos vencidos (ou, com assumir=true, de outras sessões) para "
     "reconciliação. Nada é redespachado.", _obj({**_ID, "assumir": B, **POR}, ["id"]), _escrever(servico.retomar)),
    ("kg_orquestrar_reconciliar", "Fecha um despacho interrompido com o que você observou no workspace.",
     _obj({**_ID, **_TAREFA, "decisao": {"type": "string", "enum": ["concluida", "refazer"]}, "observado": S, **REV,
           "evidencias": EVIDENCIAS, **POR, **CONF},
          ["id", "tarefa", "decisao", "observado", "revisao"]), _escrever(servico.reconciliar)),
    ("kg_config_abrir", "kg:config — abre o painel local (loopback) de modelos e esforços por harness e devolve a URL.",
     _obj({"navegador": B}), _config_abrir),
    ("kg_config_mostrar", "Perfis por harness (com origem global ou do projeto), política e situação aplicada.",
     _obj({"harness": H}), _config_mostrar),
    ("kg_migrar_openspec", "Importa o OpenSpec do workspace: sem aplicar=true é simulação (nada é gravado), com "
     "contagens, conflitos, erros e lacunas.",
     _obj({"origem": S, "aplicar": B, "resolucoes": O, "limite": I, **POR}), _migrar),
    ("kg_migrar_situacao", "Gates da fase 0 e quem é a autoridade normativa (a aprovação do cutover é só pela CLI).",
     _obj({}), lambda p: cutover.situacao(_raiz())),
]
