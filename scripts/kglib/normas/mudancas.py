"""Operações sobre Changes: criação, revisão otimista, apresentação, aprovação, execução, verificação e consolidação.

Estados: rascunho → proposta → aprovada → em-implementacao → verificada → arquivada (cancelada preserva o histórico).
Mudar o conteúdo normativo cria uma revisão nova e invalida aprovação e verificação; progresso, evidências e
classificação são operacionais e não mudam a revisão. Toda escrita é uma transação recuperável do projeto.
"""

import copy
import json

from . import ErroNorma, apresentacao, classificacao, conformidade, impacto, modelo, repo
from .. import arquivos, armazenamento, autoria, ciclo, segredos, toon

ESTADOS = ("rascunho", "proposta", "aprovada", "em-implementacao", "verificada", "arquivada", "cancelada")
FINAIS = ("arquivada", "cancelada")
STATUS_TAREFA = ("pendente", "em-andamento", "despachada", "concluida", "falhou", "bloqueada", "reconciliar")
HISTORICO_MAXIMO = 500
AUSENTE = object()


class Pedido:
    """Quem escreve e quando; resolvido uma vez por operação."""

    def __init__(self, raiz, por=None, sessao=None):
        self.raiz = raiz
        self.base = repo.base(raiz)
        self.por = autoria.exigir(por)
        self.sessao = (sessao or "").strip() or autoria.sessao_atual()
        self.agora = ciclo.formatar(ciclo.agora_dt())


def registrar(estado, pedido, operacao, **extra):
    """Auditoria da Change (distinta do diário do grafo): ator, sessão, revisão, instante e transição."""
    entrada = {"em": pedido.agora, "por": pedido.por, "sessao": pedido.sessao, "operacao": operacao,
               "revisao": estado["revisao"], **{k: v for k, v in extra.items() if v is not None}}
    estado["historico"] = (estado.get("historico", []) + [entrada])[-HISTORICO_MAXIMO:]
    estado["atualizadoEm"], estado["atualizadoPor"] = pedido.agora, pedido.por


def transitar(estado, pedido, destino, operacao, **extra):
    origem = estado["estado"]
    estado["estado"] = destino
    registrar(estado, pedido, operacao, de=origem, para=destino, **extra)


def _exigir_estado(c, *permitidos):
    e = c["estado"]["estado"]
    if e not in permitidos:
        raise ErroNorma("TRANSICAO_INVALIDA", f"a Change {c['contrato']['id']} está '{e}'; a operação exige "
                        + " ou ".join(f"'{p}'" for p in permitidos), "estado")


def _exigir_revisao(c, revisao, b=None):
    atual = c["estado"]["revisao"]
    if not isinstance(revisao, int) or isinstance(revisao, bool):
        raise ErroNorma("REVISAO_AUSENTE", "informe a revisão esperada", "revisao", f"A atual é {atual}")
    if revisao != atual:
        diff = []
        if b is not None:
            try:
                diff = modelo.diff_contratos(repo.ler_revisao(b, c["contrato"]["id"], revisao)["contrato"],
                                             c["contrato"])
            except ErroNorma:
                pass
        raise ErroNorma("REVISAO_CONFLITANTE", f"revisão {revisao} desatualizada: a atual é {atual}", "revisao",
                        "Releia a Change, reaplique a sua mudança sobre a atual e envie a revisão atual",
                        extra={"revisaoAtual": atual, "diff": diff})


def carregar_todas(b):
    return [repo.ler_change(b, i) for i in repo.ids(b)]


def specs_efetivas(b, contrato, specs=None, _vistas=None):
    """Specs vigentes acrescidas do que as Changes de `dependencias` (ainda abertas) vão consolidar."""
    specs = repo.ler_specs(b) if specs is None else specs
    vistas = _vistas or {contrato["id"]}
    for dep in contrato.get("dependencias", []):
        if dep in vistas or not repo.existe(b, dep):
            continue
        vistas.add(dep)
        outra = repo.ler_change(b, dep)
        if outra["estado"]["estado"] in FINAIS:
            continue
        specs = specs_efetivas(b, outra["contrato"], specs, vistas)
        novas, problemas = modelo.simular(specs, outra["contrato"], "", "")
        if not problemas:
            specs = dict(specs, **novas)
    return specs


def _ler_contrato(entrada, estrito=True):
    """(contrato normalizado, fase ou AUSENTE). A fase vem junto do contrato na entrada, mas é guardada no estado."""
    if isinstance(entrada, str):
        texto = entrada.lstrip()
        if texto.startswith("{"):
            try:
                entrada = json.loads(entrada)
            except json.JSONDecodeError as e:
                raise ErroNorma("CONTRATO_INVALIDO", f"JSON inválido: {e}", f"linha {e.lineno}")
        else:
            entrada = toon.decodificar(entrada)
    fase = AUSENTE
    if isinstance(entrada, dict) and "fase" in entrada:
        entrada = dict(entrada)
        fase = modelo.normalizar_fase(entrada.pop("fase"))
    return modelo.normalizar_contrato(entrada, estrito), fase


def _conferir_referencias(b, contrato, grafo):
    nos = {n["id"] for n in grafo["nos"]}
    problemas = []
    for i, d in enumerate(contrato["deltas"]):
        for j, n in enumerate((d.get("conteudo") or {}).get("nos", [])):
            if n not in nos:
                problemas.append({"codigo": "REFERENCIA_INVALIDA", "caminho": f"deltas[{i}].conteudo.nos[{j}]",
                                  "mensagem": f"nó inexistente no grafo: {n}"})
    deps = {contrato["id"]: contrato.get("dependencias", [])}
    for i, dep in enumerate(contrato.get("dependencias", [])):
        if not repo.existe(b, dep):
            problemas.append({"codigo": "REFERENCIA_INVALIDA", "caminho": f"dependencias[{i}]",
                              "mensagem": f"Change inexistente: {dep}"})
    for outro in repo.ids(b):
        if outro != contrato["id"]:
            deps[outro] = repo.ler_change(b, outro)["contrato"].get("dependencias", [])
    if ciclo_ := modelo.ciclo_em(deps):
        problemas.append({"codigo": "DEPENDENCIA_CICLICA", "caminho": "dependencias",
                          "mensagem": "Changes dependem umas das outras em ciclo: " + " → ".join(ciclo_)})
    return problemas


def _recusar(problemas):
    if problemas:
        p = problemas[0]
        resto = f" (e mais {len(problemas) - 1}; veja 'erros')" if len(problemas) > 1 else ""
        raise ErroNorma(p["codigo"], p["mensagem"] + resto, p.get("caminho", ""), p.get("dica", ""), erros=problemas)


def _problemas_delta(b, contrato):
    _, problemas = modelo.simular(specs_efetivas(b, contrato), contrato)
    return problemas


def contexto_apresentacao(raiz, b, c, com_relatorios=True):
    grafo = armazenamento.carregar(raiz)
    specs = specs_efetivas(b, c["contrato"])
    ctx = {"contrato": c["contrato"], "estado": c["estado"], "revisao": c["estado"]["revisao"],
           "hash": c["estado"]["hash"], "specs": specs, "grafo": grafo}
    if com_relatorios:
        rastreio = repo.ler_registro(b, "rastreabilidade", {})
        ctx["impacto"] = impacto.analisar(c["contrato"], ctx["revisao"], ctx["hash"], specs, grafo, rastreio,
                                          raiz=raiz)
        ctx["conflitos"] = conflitos_de(b, c, specs)
        ctx["conformidade"] = conformidade.matriz(raiz, c["contrato"], c["estado"])
    return ctx


def conflitos_de(b, c, specs=None, todas=None):
    specs = specs if specs is not None else repo.ler_specs(b)
    outras = todas if todas is not None else carregar_todas(b)
    return impacto.conflitos(c, outras, specs, repo.ler_registro(b, "conflitos", {}))


def _exigir_sem_bloqueios(b, c, acao):
    bloqueios = [x for x in conflitos_de(b, c, specs_efetivas(b, c["contrato"])) if x["bloqueia"]]
    if bloqueios:
        raise ErroNorma("CONFLITO_BLOQUEANTE", f"não é possível {acao}: {bloqueios[0]['mensagem']}"
                        + (f" (e mais {len(bloqueios) - 1})" if len(bloqueios) > 1 else ""), "conflitos",
                        "Resolva com 'kg change resolver' ou faça rebase", erros=bloqueios)


def _estado_apresentacao(c):
    return apresentacao.situacao(c.get("canvas"), c["estado"]["revisao"], c["estado"]["hash"])


def _validar_canvas(raiz, b, c, canvas):
    problemas, avisos = apresentacao.validar(canvas, contexto_apresentacao(raiz, b, c))
    if problemas:
        _recusar(problemas)
    return avisos


def _tarefa_nova(pedido, info=None):
    t = {"status": "pendente", "tentativas": [], "atualizadoEm": pedido.agora, "atualizadoPor": pedido.por}
    if info:
        t.update(info, origemNivel="proposta",
                 historicoNivel=[{"nivel": info["nivel"], "motivo": info["justificativa"], "em": pedido.agora,
                                  "por": pedido.por, "origem": "proposta"}])
    return t


def _tarefa_na_nova_revisao(op, definicao_mudou, pedido):
    """Concluída e inalterada continua; o resto volta à fila: bloqueios e despachos falavam da revisão antiga."""
    status = op.get("status", "pendente")
    if (status == "concluida" and not definicao_mudou) or (status == "pendente" and not op.get("lease")):
        return op
    op = dict(op, status="pendente", atualizadoEm=pedido.agora, atualizadoPor=pedido.por)
    op.pop("nota", None)
    if lease := op.pop("lease", None):  # o pacote entregue ao executor ficou velho: o resultado dele não vale
        op["tentativas"] = op.get("tentativas", []) + [{
            "n": lease["tentativa"], "lease": lease["token"], "agente": lease["agente"], "harness": lease["harness"],
            "nivel": lease["nivel"], "perfilSolicitado": lease["perfil"], "inicio": lease["em"], "fim": pedido.agora,
            "resultado": "descartada", "causa": "outro", "resumo": "a Change ganhou uma revisão nova",
            "por": pedido.por, "sessao": pedido.sessao}]
    return op


def _classificacoes(contrato, classificacoes):
    classificacoes = classificacoes or {}
    ids = {t["id"] for t in contrato["tarefas"]}
    if not isinstance(classificacoes, dict) or set(classificacoes) - ids:
        raise ErroNorma("CLASSIFICACAO_INVALIDA", "classificação para tarefa inexistente: "
                        + ", ".join(sorted(set(classificacoes or {}) - ids)), "classificacoes")
    return {k: classificacao.classificar(v) for k, v in classificacoes.items()}


def _resumo(c, avisos=None):
    estado = c["estado"]
    saida = {"id": c["contrato"]["id"], "titulo": c["contrato"]["titulo"], "estado": estado["estado"],
             "revisao": estado["revisao"], "hash": estado["hash"], "apresentacao": _estado_apresentacao(c)}
    if estado.get("fase"):
        saida["fase"] = estado["fase"]
    if c.get("canvas"):
        saida["canvasHash"] = c["manifesto"].get("canvas", {}).get("conteudo")
    if avisos:
        saida["avisos"] = avisos
    return saida


# ------------------------------------------------------------------ criação e revisão

def criar(raiz, contrato, canvas=None, classificacoes=None, por=None, sessao=None, simular=False):
    pedido = Pedido(raiz, por, sessao)
    contrato, fase = _ler_contrato(contrato)
    segredos.exigir_sem_segredos(contrato, "change.toon")
    with arquivos.transacao(pedido.base) as lote:
        b = pedido.base
        if repo.existe(b, contrato["id"]):
            raise ErroNorma("CHANGE_JA_EXISTE", f"a Change {contrato['id']} já existe", "id",
                            "Use 'kg change revisar' com a revisão atual, ou outro id")
        grafo = armazenamento.carregar(raiz)
        _recusar(_conferir_referencias(b, contrato, grafo))
        modelo.preencher_bases(contrato, specs_efetivas(b, contrato))
        _recusar(_problemas_delta(b, contrato))
        classes = _classificacoes(contrato, classificacoes)
        hash_ = modelo.hash_contrato(contrato)
        estado = {"versao": 1, "id": contrato["id"], "estado": "rascunho", "revisao": 1, "hash": hash_,
                  "criadoEm": pedido.agora, "criadoPor": pedido.por, "aprovacao": None, "verificacao": None,
                  "consolidacao": None, "evidencias": [], "historico": [],
                  "tarefas": {t["id"]: _tarefa_nova(pedido, classes.get(t["id"])) for t in contrato["tarefas"]}}
        if fase not in (AUSENTE, None):
            estado["fase"] = fase
        registrar(estado, pedido, "criar", para="rascunho")
        c = {"contrato": contrato, "estado": estado, "canvas": None,
             "manifesto": {"revisoes": [{"revisao": 1, "hash": hash_, "em": pedido.agora, "por": pedido.por}]}}
        nos = [n["id"] for n in grafo["nos"]]
        canvas = canvas or apresentacao.gerar(contrato, 1, hash_, nos)
        avisos = _validar_canvas(raiz, b, c, canvas)
        c["canvas"] = canvas
        if not simular:
            repo.gravar_change(lote, c, contrato_mudou=True)
    return dict(_resumo(c, avisos), simulado=True) if simular else _resumo(c, avisos)


def revisar(raiz, cid, contrato, revisao, canvas=None, classificacoes=None, por=None, sessao=None, nota=None):
    """Substitui o contrato a partir da revisão `revisao`; sem mudança semântica, a revisão não avança."""
    pedido = Pedido(raiz, por, sessao)
    contrato, fase = _ler_contrato(contrato)
    segredos.exigir_sem_segredos(contrato, "change.toon")
    with arquivos.transacao(pedido.base) as lote:
        b = pedido.base
        c = repo.ler_change(b, cid)
        _exigir_estado(c, *(e for e in ESTADOS if e not in FINAIS))
        _exigir_revisao(c, revisao, b)
        if contrato["id"] != cid:
            raise ErroNorma("CONTRATO_INVALIDO", f"o contrato é da Change {contrato['id']}, não {cid}", "id")
        if fase is not AUSENTE:
            _mudar_fase(c["estado"], pedido, fase)
        return _publicar_revisao(pedido, lote, c, contrato, canvas, classificacoes, nota, "revisar")


def _publicar_revisao(pedido, lote, c, contrato, canvas, classificacoes, nota, operacao):
    raiz, b = pedido.raiz, pedido.base
    estado, anterior = c["estado"], c["contrato"]
    grafo = armazenamento.carregar(raiz)
    _recusar(_conferir_referencias(b, contrato, grafo))
    modelo.preencher_bases(contrato, specs_efetivas(b, contrato), anterior)
    # baseline divergente não impede revisar (o rebase é explícito e a aprovação continua bloqueada por ela)
    _recusar([p for p in _problemas_delta(b, contrato) if p["codigo"] != "BASELINE_DIVERGENTE"])
    classes = _classificacoes(contrato, classificacoes)
    hash_ = modelo.hash_contrato(contrato)
    mudou = hash_ != estado["hash"]
    if mudou:
        estado["revisao"] += 1
        estado["hash"] = hash_
        invalidadas = [k for k in ("aprovacao", "verificacao") if estado.get(k)]
        estado["aprovacao"] = estado["verificacao"] = None
        antigas = {t["id"]: t for t in anterior["tarefas"]}
        tarefas = {}
        for t in contrato["tarefas"]:
            op = estado["tarefas"].get(t["id"])
            if op is None:
                op = _tarefa_nova(pedido)
            else:
                op = _tarefa_na_nova_revisao(op, antigas.get(t["id"]) != t, pedido)
            tarefas[t["id"]] = op
        estado["tarefas"] = tarefas
        c["contrato"] = contrato
        c["manifesto"]["revisoes"].append({"revisao": estado["revisao"], "hash": hash_, "em": pedido.agora,
                                           "por": pedido.por})
    for tid, info in classes.items():
        _aplicar_nivel(estado["tarefas"][tid], info, pedido, "proposta")
    avisos = []
    if canvas is not None:
        avisos = _validar_canvas(raiz, b, c, canvas)
        c["canvas"] = canvas
    if mudou:
        destino = "rascunho" if estado["estado"] == "rascunho" or _estado_apresentacao(c) != "atual" else "proposta"
        transitar(estado, pedido, destino, operacao, nota=nota,
                  invalidou=invalidadas or None)
    else:
        registrar(estado, pedido, "reapresentar" if canvas is not None else operacao, nota=nota)
    repo.gravar_change(lote, c, contrato_mudou=mudou)
    return dict(_resumo(c, avisos), mudouRevisao=mudou)


def publicar_canvas(raiz, cid, revisao, canvas=None, base_canvas=None, por=None, sessao=None):
    """Publica a apresentação da revisão atual; `canvas` None regenera conservando a narrativa. Não muda a semântica."""
    pedido = Pedido(raiz, por, sessao)
    with arquivos.transacao(pedido.base) as lote:
        b = pedido.base
        c = repo.ler_change(b, cid)
        _exigir_estado(c, *(e for e in ESTADOS if e not in FINAIS))
        _exigir_revisao(c, revisao, b)
        atual = c["manifesto"].get("canvas", {}).get("conteudo")
        if canvas is not None and _estado_apresentacao(c) == "atual" and base_canvas != atual:
            raise ErroNorma("APRESENTACAO_CONFLITANTE", "outra apresentação desta revisão já está publicada",
                            "canvasBase", "Releia o canvas e envie canvasBase com o hash atual",
                            extra={"revisaoAtual": revisao, "canvasHash": atual})
        grafo = armazenamento.carregar(raiz)
        if canvas is None:
            canvas = apresentacao.atualizar(c.get("canvas"), c["contrato"], revisao, c["estado"]["hash"],
                                            [n["id"] for n in grafo["nos"]])
        avisos = _validar_canvas(raiz, b, c, canvas)
        c["canvas"] = canvas
        registrar(c["estado"], pedido, "reapresentar")
        repo.gravar_change(lote, c)
    return _resumo(c, avisos)


# ------------------------------------------------------------------ validação

def problemas_para_propor(raiz, b, c):
    """Tudo que falta para a revisão atual ser proposta/aprovada, com caminhos."""
    contrato, estado = c["contrato"], c["estado"]
    problemas = list(_problemas_delta(b, contrato))
    problemas += _conferir_referencias(b, contrato, armazenamento.carregar(raiz))

    def add(codigo, caminho, mensagem, dica=""):
        problemas.append({"codigo": codigo, "caminho": caminho, "mensagem": mensagem, **({"dica": dica} if dica else {})})

    if not contrato["deltas"]:
        add("CHANGE_INCOMPLETA", "deltas", "a Change não altera nenhum requisito")
    if not contrato["tarefas"]:
        add("CHANGE_INCOMPLETA", "tarefas", "a Change não tem tarefas")
    if not contrato["decisoes"] and not contrato["design"]:
        add("CHANGE_INCOMPLETA", "design", "registre o design ou ao menos uma decisão")
    for t in contrato["tarefas"]:
        if not estado["tarefas"].get(t["id"], {}).get("nivel"):
            add("TAREFA_SEM_CLASSIFICACAO", f"tarefas.{t['id']}", f"tarefa {t['id']} sem nível e justificativa",
                "Envie classificacoes: {\"" + t["id"] + "\": {nivel, justificativa}}")
    if not c.get("canvas"):
        add("APRESENTACAO_AUSENTE", "canvas", "a Change não tem canvas publicado")
    else:
        ap, _ = apresentacao.validar(c["canvas"], contexto_apresentacao(raiz, b, c))
        problemas += ap
    return problemas


def validar(raiz, cid):
    b = repo.base(raiz)
    with arquivos.leitura(b):
        c = repo.ler_change(b, cid)
        if c["estado"]["estado"] in FINAIS:
            return dict(_resumo(c), problemas=[], conflitos=[], pronta=False)
        problemas = problemas_para_propor(raiz, b, c)
        conflitos = conflitos_de(b, c, specs_efetivas(b, c["contrato"]))
    return dict(_resumo(c), problemas=problemas, conflitos=conflitos,
                pronta=not problemas and not any(x["bloqueia"] for x in conflitos))


def simulacao(raiz, cid):
    """Como ficariam as specs se a Change fosse consolidada agora (não grava)."""
    b = repo.base(raiz)
    with arquivos.leitura(b):
        c = repo.ler_change(b, cid)
        specs = specs_efetivas(b, c["contrato"])
        novas, problemas = modelo.simular(specs, c["contrato"], ciclo.formatar(ciclo.agora_dt()), "simulacao")
    return {"id": cid, "revisao": c["estado"]["revisao"], "problemas": problemas,
            "specs": [] if problemas else [novas[k] for k in sorted(novas)]}


# ------------------------------------------------------------------ ciclo de vida

def _mudar_fase(estado, pedido, fase):
    """Grava a fase no estado e registra a troca; devolve False quando nada mudou."""
    anterior = estado.get("fase")
    if anterior == fase:
        return False
    if fase is None:
        estado.pop("fase", None)
    else:
        estado["fase"] = fase
    registrar(estado, pedido, "fase", faseAnterior=(anterior or {}).get("id"), fase=(fase or {}).get("id"))
    return True


def definir_fase(raiz, cid, fase, por=None, sessao=None):
    """Define (ou remove, com None) a fase de planejamento em qualquer estado, sem nova revisão nem invalidar a
    aprovação: a fase fica no estado.json, fora do hash normativo."""
    fase = modelo.normalizar_fase(fase)
    pedido, tx = _transacao_change(raiz, cid, por, sessao)
    with tx as lote:
        c = repo.ler_change(pedido.base, cid)
        mudou = _mudar_fase(c["estado"], pedido, fase)
        if mudou:
            repo.gravar_change(lote, c)
    return dict(_resumo(c), mudou=mudou)


def _transacao_change(raiz, cid, por, sessao):
    pedido = Pedido(raiz, por, sessao)
    return pedido, arquivos.transacao(pedido.base)


def propor(raiz, cid, revisao, por=None, sessao=None):
    pedido, tx = _transacao_change(raiz, cid, por, sessao)
    with tx as lote:
        c = repo.ler_change(pedido.base, cid)
        _exigir_estado(c, "rascunho", "proposta")
        _exigir_revisao(c, revisao, pedido.base)
        _recusar(problemas_para_propor(raiz, pedido.base, c))
        if c["estado"]["estado"] != "proposta":
            transitar(c["estado"], pedido, "proposta", "propor")
            repo.gravar_change(lote, c)
    return _resumo(c)


def aprovar(raiz, cid, revisao, aprovado_por, confirmacao, por=None, sessao=None):
    """Registra a aprovação humana desta revisão (obtida na conversa; o agente só a registra)."""
    pedido, tx = _transacao_change(raiz, cid, por, sessao)
    with tx as lote:
        c = repo.ler_change(pedido.base, cid)
        estado = c["estado"]
        _exigir_estado(c, "proposta", "aprovada")
        _exigir_revisao(c, revisao, pedido.base)
        nome, frase = conformidade.aprovacao_humana(aprovado_por, confirmacao, pedido.por)
        if estado["estado"] == "aprovada" and estado.get("aprovacao", {}).get("hash") == estado["hash"]:
            return dict(_resumo(c), aprovacao=estado["aprovacao"], jaAprovada=True)
        _recusar(problemas_para_propor(raiz, pedido.base, c))
        _exigir_sem_bloqueios(pedido.base, c, "aprovar")
        estado["aprovacao"] = {"revisao": revisao, "hash": estado["hash"], "aprovadoPor": nome, "confirmacao": frase,
                               "registradoPor": pedido.por, "sessao": pedido.sessao, "em": pedido.agora,
                               "canvas": c["manifesto"]["canvas"]["conteudo"]}
        transitar(estado, pedido, "aprovada", "aprovar", aprovadoPor=nome)
        repo.gravar_change(lote, c)
    return dict(_resumo(c), aprovacao=c["estado"]["aprovacao"])


def exigir_aprovacao(c):
    a = c["estado"].get("aprovacao")
    if not a or a.get("hash") != c["estado"]["hash"] or a.get("revisao") != c["estado"]["revisao"]:
        raise ErroNorma("APROVACAO_AUSENTE", f"a revisão {c['estado']['revisao']} não tem aprovação humana válida",
                        "aprovacao", "Apresente a revisão ao usuário e registre a aprovação (kg change aprovar)")


def _exigir_dependencias(b, c):
    pendentes = [d for d in c["contrato"].get("dependencias", [])
                 if not repo.existe(b, d) or repo.ler_change(b, d)["estado"]["estado"] != "arquivada"]
    if pendentes:
        raise ErroNorma("DEPENDENCIA_PENDENTE", "Changes das quais esta depende ainda não foram arquivadas: "
                        + ", ".join(pendentes), "dependencias")


def iniciar(raiz, cid, revisao, por=None, sessao=None):
    pedido, tx = _transacao_change(raiz, cid, por, sessao)
    with tx as lote:
        c = repo.ler_change(pedido.base, cid)
        _exigir_estado(c, "aprovada", "em-implementacao")
        _exigir_revisao(c, revisao, pedido.base)
        exigir_aprovacao(c)
        _exigir_dependencias(pedido.base, c)
        _exigir_sem_bloqueios(pedido.base, c, "iniciar a implementação")
        if c["estado"]["estado"] != "em-implementacao":
            transitar(c["estado"], pedido, "em-implementacao", "iniciar")
            repo.gravar_change(lote, c)
    return _resumo(c)


def exigir_em_execucao(c, pedido, operacao):
    """Execução exige revisão aprovada; mexer numa Change verificada devolve-a à implementação."""
    _exigir_estado(c, "em-implementacao", "verificada")
    exigir_aprovacao(c)
    if c["estado"]["estado"] == "verificada":
        c["estado"]["verificacao"] = None
        transitar(c["estado"], pedido, "em-implementacao", operacao, nota="verificação invalidada")


def tarefa_de(c, tid):
    t = next((x for x in c["contrato"]["tarefas"] if x["id"] == tid), None)
    if t is None:
        raise ErroNorma("TAREFA_INEXISTENTE", f"tarefa inexistente: {tid}", "tarefa")
    return t


def dependencias_pendentes(c, t):
    return [d for d in t["depende"] if c["estado"]["tarefas"].get(d, {}).get("status") != "concluida"]


def atualizar_tarefa(raiz, cid, tid, status, revisao, nota=None, por=None, sessao=None):
    """Progresso operacional: não muda a revisão nem invalida a aprovação."""
    if status not in ("pendente", "em-andamento", "concluida", "bloqueada", "falhou"):
        raise ErroNorma("STATUS_INVALIDO", f"status inválido: {status!r}", "status",
                        "Use pendente, em-andamento, concluida, bloqueada ou falhou")
    pedido, tx = _transacao_change(raiz, cid, por, sessao)
    with tx as lote:
        c = repo.ler_change(pedido.base, cid)
        _exigir_revisao(c, revisao, pedido.base)
        t = tarefa_de(c, tid)
        op = c["estado"]["tarefas"][tid]
        if op.get("status") == status:
            return dict(_resumo(c), tarefa=tid, status=status, inalterado=True)
        exigir_em_execucao(c, pedido, "tarefa")
        if op.get("lease"):
            raise ErroNorma("TAREFA_DESPACHADA", f"a tarefa {tid} está despachada a {op['lease']['agente']}", "tarefa",
                            "Registre o resultado pelo orquestrador (kg orquestrar resultado)")
        if status in ("em-andamento", "concluida") and (faltam := dependencias_pendentes(c, t)):
            raise ErroNorma("DEPENDENCIA_PENDENTE", f"a tarefa {tid} depende de: {', '.join(faltam)}", "tarefa")
        op.update(status=status, atualizadoEm=pedido.agora, atualizadoPor=pedido.por)
        if nota:
            segredos.exigir_sem_segredos({"nota": nota}, "nota")
            op["nota"] = nota[:2000]
        registrar(c["estado"], pedido, "tarefa", tarefa=tid, status=status, nota=nota)
        repo.gravar_change(lote, c)
    return dict(_resumo(c), tarefa=tid, status=status)


def _aplicar_nivel(op, info, pedido, origem, extra=None):
    if op.get("nivel") == info["nivel"] and op.get("justificativa") == info["justificativa"]:
        return False
    op.update(info, origemNivel=origem, atualizadoEm=pedido.agora, atualizadoPor=pedido.por)
    if "sugerido" not in info:
        op.pop("sugerido", None)
    op["historicoNivel"] = op.get("historicoNivel", []) + [
        {"nivel": info["nivel"], "motivo": info["justificativa"], "em": pedido.agora, "por": pedido.por,
         "origem": origem, **(extra or {})}]
    return True


def reclassificar(raiz, cid, tid, nivel, motivo, revisao, aprovado_por=None, confirmacao=None, por=None, sessao=None):
    """Override do nível antes da execução: pelo usuário (com aprovadoPor) ou pelo orquestrador, sempre com motivo."""
    pedido, tx = _transacao_change(raiz, cid, por, sessao)
    with tx as lote:
        c = repo.ler_change(pedido.base, cid)
        _exigir_estado(c, *(e for e in ESTADOS if e not in FINAIS))
        _exigir_revisao(c, revisao, pedido.base)
        tarefa_de(c, tid)
        op = c["estado"]["tarefas"][tid]
        if op.get("lease") or op.get("status") in ("despachada", "concluida"):
            raise ErroNorma("TAREFA_EM_EXECUCAO", f"a tarefa {tid} já está {op.get('status')}: o nível só muda antes "
                            "da execução", "tarefa")
        info = classificacao.classificar({"nivel": nivel, "justificativa": motivo, "criterios": op.get("criterios")})
        extra, origem = {}, "orquestrador"
        if aprovado_por or confirmacao:
            nome, frase = conformidade.aprovacao_humana(aprovado_por, confirmacao, pedido.por)
            extra, origem = {"decididoPor": nome, "confirmacao": frase}, "usuario"
        elif op.get("origemNivel") == "usuario" and op.get("nivel") != nivel:
            raise ErroNorma("OVERRIDE_DO_USUARIO", "o nível foi escolhido pelo usuário; só o usuário pode trocá-lo",
                            "nivel", "Peça a decisão e informe aprovadoPor e confirmacao")
        if _aplicar_nivel(op, info, pedido, origem, extra):
            registrar(c["estado"], pedido, "reclassificar", tarefa=tid, nivel=nivel, nota=motivo, origem=origem)
            repo.gravar_change(lote, c)
    return dict(_resumo(c), tarefa=tid, nivel=nivel, origem=origem)


def registrar_evidencia(raiz, cid, revisao, dados, executado=None, por=None, sessao=None):
    pedido, tx = _transacao_change(raiz, cid, por, sessao)
    with tx as lote:
        c = repo.ler_change(pedido.base, cid)
        _exigir_estado(c, "em-implementacao", "verificada")
        _exigir_revisao(c, revisao, pedido.base)
        exigir_aprovacao(c)
        ev = conformidade.montar_evidencia(raiz, c["contrato"], c["estado"], dados, pedido.por, pedido.sessao,
                                           pedido.agora, executado)
        c["estado"]["evidencias"].append(ev)
        registrar(c["estado"], pedido, "evidencia", evidencia=ev["id"], cenario=ev["cenario"],
                  resultado=ev["resultado"])
        if c["estado"]["estado"] == "verificada" and not conformidade.matriz(raiz, c["contrato"],
                                                                            c["estado"])["verificavel"]:
            c["estado"]["verificacao"] = None
            transitar(c["estado"], pedido, "em-implementacao", "evidencia", nota="verificação invalidada")
        repo.gravar_change(lote, c)
    return dict(_resumo(c), evidencia=ev)


def verificar(raiz, cid, revisao, por=None, sessao=None):
    """Avalia a matriz de conformidade; só passa a 'verificada' com tarefas concluídas e todo cenário comprovado."""
    pedido, tx = _transacao_change(raiz, cid, por, sessao)
    falha = None
    with tx as lote:
        c = repo.ler_change(pedido.base, cid)
        _exigir_estado(c, "em-implementacao", "verificada")
        _exigir_revisao(c, revisao, pedido.base)
        exigir_aprovacao(c)
        m = conformidade.matriz(raiz, c["contrato"], c["estado"])
        resumo = {"revisao": revisao, "hash": c["estado"]["hash"], "em": pedido.agora, "por": pedido.por,
                  "sessao": pedido.sessao, "resumo": m["resumo"],
                  "resultado": "aprovado" if m["verificavel"] else "reprovado"}
        if m["verificavel"]:
            c["estado"]["verificacao"] = resumo
            if c["estado"]["estado"] != "verificada":
                transitar(c["estado"], pedido, "verificada", "verificar")
            else:
                registrar(c["estado"], pedido, "verificar", resultado="aprovado")
        else:
            falha = m
            c["estado"]["verificacao"] = None
            if c["estado"]["estado"] == "verificada":
                transitar(c["estado"], pedido, "em-implementacao", "verificar", resultado="reprovado")
            else:
                registrar(c["estado"], pedido, "verificar", resultado="reprovado")
        repo.gravar_change(lote, c)
    if falha:
        faltas = [f"tarefa pendente: {t}" for t in falha["tarefasPendentes"]] + \
                 [f"{x['ref']}: {x['estado']}" for x in falha["cenarios"] if x["ref"] in falha["semProva"]]
        raise ErroNorma("VERIFICACAO_REPROVADA", "a Change não está verificada: " + "; ".join(faltas[:8]),
                        "conformidade", "Complete as tarefas e registre evidências para cada cenário",
                        extra={"matriz": falha})
    return dict(_resumo(c), verificacao=c["estado"]["verificacao"], matriz=m)


def arquivar(raiz, cid, revisao=None, por=None, sessao=None):
    """Consolida os deltas nas specs numa única transação; repetir o mesmo arquivamento não muda nada."""
    pedido, tx = _transacao_change(raiz, cid, por, sessao)
    reprovada = None
    with tx as lote:
        b = pedido.base
        c = repo.ler_change(b, cid)
        estado = c["estado"]
        if estado["estado"] == "arquivada":
            return dict(_resumo(c), consolidacao=estado["consolidacao"], jaArquivada=True)
        _exigir_estado(c, "verificada")
        _exigir_revisao(c, revisao, b)
        exigir_aprovacao(c)
        if (estado.get("verificacao") or {}).get("hash") != estado["hash"]:
            raise ErroNorma("VERIFICACAO_AUSENTE", "não há verificação válida desta revisão", "verificacao")
        m = conformidade.matriz(raiz, c["contrato"], estado)
        if not m["verificavel"]:
            reprovada = m
            estado["verificacao"] = None
            transitar(estado, pedido, "em-implementacao", "arquivar", nota="a verificação deixou de valer")
            repo.gravar_change(lote, c)
        else:
            _exigir_dependencias(b, c)
            _exigir_sem_bloqueios(b, c, "arquivar")
            specs = repo.ler_specs(b)
            novas, problemas = modelo.simular(specs, c["contrato"], pedido.agora, pedido.por)
            _recusar(problemas)
            antes = {d["id"]: copy.deepcopy(modelo.requisito_de(specs.get(d["capacidade"]), d["requisito"]))
                     for d in c["contrato"]["deltas"]}
            for spec in novas.values():
                repo.gravar_spec(lote, spec)
            rastreio = repo.ler_registro(b, "rastreabilidade", {})
            for d in c["contrato"]["deltas"]:
                if d["operacao"] == "remover":
                    rastreio.pop(modelo.ref_requisito(d["capacidade"], d["requisito"]), None)
            for ref, info in conformidade.rastreio_consolidado(raiz, c["contrato"], estado,
                                                               armazenamento.carregar(raiz), pedido.agora).items():
                anterior = rastreio.get(ref, {})
                if not info["fontes"]:
                    info["fontes"] = anterior.get("fontes", [])
                if not info["nos"]:
                    info["nos"] = anterior.get("nos", [])
                rastreio[ref] = info
            repo.gravar_registro(lote, "rastreabilidade", rastreio)
            estado["consolidacao"] = {"em": pedido.agora, "por": pedido.por, "sessao": pedido.sessao,
                                      "revisao": revisao, "antes": {k: v for k, v in antes.items() if v},
                                      "specs": {cap: s["revisao"] for cap, s in sorted(novas.items())}}
            transitar(estado, pedido, "arquivada", "arquivar")
            repo.gravar_change(lote, c)
    if reprovada:
        raise ErroNorma("VERIFICACAO_REPROVADA", "a verificação deixou de valer (fonte ou evidência mudou): "
                        + ", ".join(reprovada["semProva"] or reprovada["tarefasPendentes"]), "conformidade",
                        "Refaça a verificação antes de arquivar", extra={"matriz": reprovada})
    return dict(_resumo(c), consolidacao=c["estado"]["consolidacao"])


def cancelar(raiz, cid, motivo, por=None, sessao=None):
    if not (motivo or "").strip():
        raise ErroNorma("MOTIVO_AUSENTE", "informe por que a Change é cancelada", "motivo")
    pedido, tx = _transacao_change(raiz, cid, por, sessao)
    with tx as lote:
        c = repo.ler_change(pedido.base, cid)
        if c["estado"]["estado"] == "cancelada":
            return dict(_resumo(c), jaCancelada=True)
        _exigir_estado(c, *(e for e in ESTADOS if e != "arquivada"))
        segredos.exigir_sem_segredos({"motivo": motivo}, "motivo")
        for op in c["estado"]["tarefas"].values():
            op.pop("lease", None)
        transitar(c["estado"], pedido, "cancelada", "cancelar", nota=motivo.strip()[:2000])
        repo.gravar_change(lote, c)
    return _resumo(c)


# ------------------------------------------------------------------ rebase e conflitos

def rebase(raiz, cid, revisao, resolucoes, canvas=None, por=None, sessao=None):
    """Move a Change para a baseline vigente com uma decisão explícita para cada delta divergente.

    `resolucoes`: {deltaId: {acao: manter|substituir|descartar, justificativa, delta?}}."""
    pedido, tx = _transacao_change(raiz, cid, por, sessao)
    with tx as lote:
        b = pedido.base
        c = repo.ler_change(b, cid)
        _exigir_estado(c, *(e for e in ESTADOS if e not in FINAIS))
        _exigir_revisao(c, revisao, b)
        contrato = copy.deepcopy(c["contrato"])
        specs = specs_efetivas(b, contrato)
        divergentes = {}
        for d in contrato["deltas"]:
            spec = specs.get(d["capacidade"])
            r = modelo.requisito_de(spec, d["requisito"])
            if d["operacao"] == "adicionar":
                if r or any(x["id"] == d["requisito"] for x in (spec or {}).get("removidos", [])):
                    divergentes[d["id"]] = None
            elif not r or (d.get("base") or {}).get("hash") != r["hash"] \
                    or (d.get("base") or {}).get("revisao") != r["revisao"]:
                divergentes[d["id"]] = r
        if not divergentes:
            raise ErroNorma("REBASE_DESNECESSARIO", "nenhum delta diverge da baseline vigente", "deltas")
        resolucoes = resolucoes or {}
        faltam = sorted(set(divergentes) - set(resolucoes))
        if faltam or set(resolucoes) - set(divergentes):
            raise ErroNorma("REBASE_SEM_RESOLUCAO", "informe uma resolução para cada delta divergente (e só para eles): "
                            + ", ".join(faltam or sorted(set(resolucoes) - set(divergentes))), "resolucoes",
                            "acao: manter, substituir (com 'delta') ou descartar; sempre com justificativa",
                            extra={"divergentes": {k: v for k, v in divergentes.items()}})
        novos, notas = [], []
        for d in contrato["deltas"]:
            if d["id"] not in divergentes:
                novos.append(d)
                continue
            res, vigente = resolucoes[d["id"]], divergentes[d["id"]]
            acao, motivo = (res or {}).get("acao"), ((res or {}).get("justificativa") or "").strip()
            if acao not in ("manter", "substituir", "descartar") or not motivo:
                raise ErroNorma("REBASE_SEM_RESOLUCAO", "cada resolução precisa de acao e justificativa",
                                f"resolucoes.{d['id']}")
            notas.append(f"{d['id']}: {acao} — {motivo}")
            if acao == "descartar":
                continue
            if acao == "manter":
                if not vigente:
                    raise ErroNorma("REBASE_IMPOSSIVEL", f"{d['id']}: não há como manter (requisito ausente ou "
                                    "identidade já usada); substitua ou descarte", f"resolucoes.{d['id']}")
                d.pop("base", None)
            else:
                if not isinstance(res.get("delta"), dict):
                    raise ErroNorma("REBASE_SEM_RESOLUCAO", "'substituir' exige o novo delta em 'delta'",
                                    f"resolucoes.{d['id']}.delta")
                d = dict(res["delta"], id=d["id"])
                d.pop("base", None)
            if d.get("operacao") != "adicionar":
                r = modelo.requisito_de(specs.get(d.get("capacidade")), d.get("requisito"))
                if r:
                    d["base"] = {"revisao": r["revisao"], "hash": r["hash"]}
            novos.append(d)
        contrato["deltas"] = novos
        contrato = modelo.normalizar_contrato(contrato)
        segredos.exigir_sem_segredos(contrato, "change.toon")
        grafo = armazenamento.carregar(raiz)
        if canvas is None:
            hash_ = modelo.hash_contrato(contrato)
            canvas = apresentacao.atualizar(c.get("canvas"), contrato, c["estado"]["revisao"] + 1, hash_,
                                            [n["id"] for n in grafo["nos"]])
        return _publicar_revisao(pedido, lote, c, contrato, canvas, None, "; ".join(notas), "rebase")


def resolver_conflito(raiz, cid, conflito, precedente, justificativa, aprovado_por=None, confirmacao=None, por=None,
                      sessao=None):
    """Resolução explícita: diz qual Change segue primeiro. A outra continua bloqueada até rebase ou cancelamento."""
    pedido, tx = _transacao_change(raiz, cid, por, sessao)
    with tx as lote:
        b = pedido.base
        c = repo.ler_change(b, cid)
        item = next((x for x in conflitos_de(b, c) if x["id"] == conflito), None)
        if item is None:
            raise ErroNorma("CONFLITO_INEXISTENTE", f"conflito não encontrado nesta revisão: {conflito}", "conflito",
                            "Liste com 'kg change conflitos'")
        if item["tipo"] == "baseline-divergente":
            raise ErroNorma("CONFLITO_EXIGE_REBASE", "baseline divergente só se resolve com rebase explícito",
                            "conflito", "Use 'kg change rebase'")
        envolvidas = [cid, *item["outras"]]
        if precedente not in envolvidas:
            raise ErroNorma("RESOLUCAO_INVALIDA", "precedente deve ser uma das Changes em conflito: "
                            + ", ".join(envolvidas), "precedente")
        if not (justificativa or "").strip():
            raise ErroNorma("RESOLUCAO_INVALIDA", "a resolução exige justificativa", "justificativa")
        segredos.exigir_sem_segredos({"j": justificativa}, "justificativa")
        registro = {"precedente": precedente, "justificativa": justificativa.strip()[:2000], "tipo": item["tipo"],
                    "changes": envolvidas, "por": pedido.por, "sessao": pedido.sessao, "em": pedido.agora}
        if aprovado_por or confirmacao:
            nome, frase = conformidade.aprovacao_humana(aprovado_por, confirmacao, pedido.por)
            registro.update(aprovadoPor=nome, confirmacao=frase)
        registros = repo.ler_registro(b, "conflitos", {})
        registros[conflito] = registro
        repo.gravar_registro(lote, "conflitos", registros)
        for outro in envolvidas:
            o = c if outro == cid else repo.ler_change(b, outro)
            registrar(o["estado"], pedido, "resolver-conflito", conflito=conflito, precedente=precedente,
                      nota=justificativa.strip()[:2000])
            repo.gravar_change(lote, o)
    return {"id": cid, "conflito": conflito, "resolucao": registro}
