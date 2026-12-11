"""Operações normativas recebendo dicionários: a mesma camada para a CLI, o MCP e o visualizador."""

from . import ErroNorma, apresentacao, conformidade, impacto, modelo, mudancas, orquestracao, repo
from .. import arquivos, armazenamento, ciclo, segredos, toon

SECOES = ("motivacao", "objetivo", "escopo", "naoObjetivos", "design", "dependencias", "decisoes", "deltas", "tarefas",
          "estado", "progresso", "aprovacao", "verificacao", "consolidacao", "evidencias", "historico")


def _exigir(p, *nomes):
    for n in nomes:
        if p.get(n) in (None, ""):
            raise ErroNorma("ARGUMENTO_AUSENTE", f"informe '{n}'", n)
    return [p[n] for n in nomes]


def _escrita(func):
    """Aplica `segredo_confirmado` (confirmação explícita do cliente) só a esta chamada."""
    def interno(raiz, p):
        with segredos.confirmacao(p.get("segredo_confirmado") is True):
            return func(raiz, p)
    interno.__name__ = func.__name__
    return interno


def _quem(p):
    return {"por": p.get("por"), "sessao": p.get("sessao")}


# ------------------------------------------------------------------ leitura

def _verificacao_vencida(raiz, c):
    """True quando a Change está 'verificada' mas a matriz de hoje já não sustenta a verificação."""
    return c["estado"]["estado"] == "verificada" and not conformidade.matriz(raiz, c["contrato"],
                                                                            c["estado"])["verificavel"]


def listar(raiz, p=None):
    p = p or {}
    b = repo.base(raiz)
    with arquivos.leitura(b):
        todas = mudancas.carregar_todas(b)
        specs = repo.ler_specs(b)
        resolucoes = repo.ler_registro(b, "conflitos", {})
    saida = []
    for c in todas:
        e = c["estado"]
        if p.get("estado") and e["estado"] not in (p["estado"] if isinstance(p["estado"], list) else [p["estado"]]):
            continue
        tarefas = c["contrato"]["tarefas"]
        bloqueios = sum(x["bloqueia"] for x in impacto.conflitos(c, todas, specs, resolucoes))
        saida.append({
            "id": c["contrato"]["id"], "titulo": c["contrato"]["titulo"], "objetivo": c["contrato"]["objetivo"],
            "estado": e["estado"], "revisao": e["revisao"], "apresentacao": mudancas._estado_apresentacao(c),
            "fase": e.get("fase"),
            "tarefas": {"total": len(tarefas), "concluidas": sum(
                e["tarefas"].get(t["id"], {}).get("status") == "concluida" for t in tarefas)},
            "capacidades": sorted({d["capacidade"] for d in c["contrato"]["deltas"]}),
            "conflitosBloqueantes": bloqueios, "atualizadoEm": e.get("atualizadoEm"),
            "importada": bool(e.get("importada")),
            "verificacaoDesatualizada": _verificacao_vencida(raiz, c)})
    saida.sort(key=lambda x: (x["estado"] in mudancas.FINAIS, x.get("atualizadoEm") or "", x["id"]), reverse=False)
    return saida


def _item(c, specs, ref):
    contrato, estado = c["contrato"], c["estado"]
    tipo, _, ident = ref.partition(":")
    if tipo == "delta":
        achado = next((d for d in contrato["deltas"] if d["id"] == ident), None)
    elif tipo == "tarefa":
        achado = next((dict(t, execucao=estado["tarefas"].get(t["id"])) for t in contrato["tarefas"]
                       if t["id"] == ident), None)
    elif tipo == "decisao":
        achado = next((d for d in contrato["decisoes"] if d["id"] == ident), None)
    elif tipo == "cenario":
        achado = next((x["cenario"] for x in modelo.cenarios_aplicaveis(contrato) if x["ref"] == ident), None)
    elif tipo == "requisito" and "#" in ident:
        cap, rid = ident.split("#", 1)
        deltas = [d for d in contrato["deltas"] if (d["capacidade"], d["requisito"]) == (cap, rid)]
        achado = {"vigente": modelo.requisito_de(specs.get(cap), rid), "deltas": deltas} if deltas else None
    else:
        achado = None
    if achado is None:
        raise ErroNorma("ITEM_INEXISTENTE", f"item não encontrado na revisão atual: {ref}", "itens",
                        "Use delta:<id>, requisito:<cap>#<req>, cenario:<cap>#<req>#<cen>, tarefa:<id> ou decisao:<id>")
    return achado


def obter(raiz, p):
    """Leitura de uma Change: inteira (compacta), por `secoes`, por `itens` ou em TOON; `revisao` lê o histórico."""
    cid, = _exigir(p, "id")
    formato = p.get("formato") or "json"
    if formato not in ("json", "toon"):
        raise ErroNorma("ARGUMENTO_INVALIDO", "formato deve ser json ou toon", "formato")
    b = repo.base(raiz)
    with arquivos.leitura(b):
        c = repo.ler_change(b, cid)
        specs = mudancas.specs_efetivas(b, c["contrato"])
        revisao = p.get("revisao")
        if revisao is not None and revisao != c["estado"]["revisao"]:
            c = dict(c, contrato=repo.ler_revisao(b, cid, revisao)["contrato"])
    estado, contrato = c["estado"], c["contrato"]
    lida = revisao or estado["revisao"]
    cabecalho = {"id": cid, "titulo": contrato["titulo"], "estado": estado["estado"], "revisao": lida,
                 "revisaoAtual": estado["revisao"], "apresentacao": mudancas._estado_apresentacao(c)}
    if estado.get("fase"):
        cabecalho["fase"] = estado["fase"]
    if lida == estado["revisao"] and _verificacao_vencida(raiz, c):
        cabecalho["verificacaoDesatualizada"] = True
    if lida == estado["revisao"]:
        cabecalho.update(hash=estado["hash"], canvasHash=c["manifesto"].get("canvas", {}).get("conteudo"))
    itens, secoes = p.get("itens"), p.get("secao") or p.get("secoes")
    if itens:
        itens = [itens] if isinstance(itens, str) else itens
        dados = {ref: _item(c, specs, ref) for ref in itens}
        return dict(cabecalho, **({"toon": toon.codificar(dados)} if formato == "toon" else {"itens": dados}))
    progresso = {t["id"]: {k: v for k, v in estado["tarefas"].get(t["id"], {}).items()
                           if k in ("status", "nivel", "justificativa", "origemNivel", "nota", "resumo")}
                 for t in contrato["tarefas"]}
    if secoes:
        secoes = [secoes] if isinstance(secoes, str) else secoes
        if desconhecidas := [s for s in secoes if s not in SECOES]:
            raise ErroNorma("SECAO_INEXISTENTE", "seção inexistente: " + ", ".join(desconhecidas), "secao",
                            "Seções: " + ", ".join(SECOES))
        operacionais = {"estado": estado["estado"], "progresso": progresso, "aprovacao": estado.get("aprovacao"),
                        "verificacao": estado.get("verificacao"), "consolidacao": estado.get("consolidacao"),
                        "evidencias": estado.get("evidencias", []), "historico": estado.get("historico", [])}
        dados = {s: operacionais[s] if s in operacionais else contrato.get(s) for s in secoes}
        return dict(cabecalho, **({"toon": toon.codificar(dados)} if formato == "toon" else dados))
    if formato == "toon":
        return dict(cabecalho, toon=modelo.serializar_contrato(contrato))
    return dict(cabecalho, contrato=contrato, progresso=progresso, aprovacao=estado.get("aprovacao"),
                verificacao=estado.get("verificacao"), consolidacao=estado.get("consolidacao"))


def diff(raiz, p):
    cid, = _exigir(p, "id")
    b = repo.base(raiz)
    with arquivos.leitura(b):
        c = repo.ler_change(b, cid)
        para = p.get("para") or c["estado"]["revisao"]
        de = p.get("de") or max(1, para - 1)
        a, z = repo.ler_revisao(b, cid, de), repo.ler_revisao(b, cid, para)
    return {"id": cid, "de": de, "para": para, "mudancas": modelo.diff_contratos(a["contrato"], z["contrato"])}


def canvas(raiz, p):
    """O canvas publicado (referências) ou resolvido (conteúdo vindo da fonte canônica)."""
    cid, = _exigir(p, "id")
    v = visao(raiz, cid, p.get("revisao"))
    if p.get("resolvido"):
        return {"id": cid, "revisao": v["revisao"], "apresentacao": v["apresentacao"], "canvas": v["canvas"],
                **({"aviso": v["aviso"]} if v.get("aviso") else {})}
    b = repo.base(raiz)
    with arquivos.leitura(b):
        c = repo.ler_change(b, cid)
        publicado = c["canvas"] if not p.get("revisao") else repo.ler_revisao(b, cid, p["revisao"])["canvas"]
    return {"id": cid, "revisao": v["revisao"], "apresentacao": v["apresentacao"], "canvas": publicado,
            "canvasHash": c["manifesto"].get("canvas", {}).get("conteudo")}


def visao(raiz, cid, revisao=None):
    """Tudo que a página de uma Change mostra, sempre com o contrato e o canvas da mesma revisão."""
    b = repo.base(raiz)
    with arquivos.leitura(b):
        c = repo.ler_change(b, cid)
        atual = c["estado"]["revisao"]
        lida = int(revisao) if revisao else atual
        aviso, situacao = None, mudancas._estado_apresentacao(c)
        if lida != atual:
            antiga = repo.ler_revisao(b, cid, lida)
            rev = next(r for r in c["manifesto"]["revisoes"] if r["revisao"] == lida)
            historico = dict(c, contrato=antiga["contrato"], canvas=antiga["canvas"],
                             estado=dict(c["estado"], revisao=lida, hash=rev["hash"]))
            situacao = "historica" if antiga["canvas"] else "ausente"
            aviso = f"Revisão {lida} (histórica). A atual é a {atual}; progresso e aprovação mostrados são os de hoje."
        else:
            historico = c
            if situacao == "desatualizada":
                aviso = (f"O canvas publicado cita a revisão {c['canvas']['mudanca']['revisao']}: está desatualizado e "
                         "bloqueia a aprovação. Abaixo, a visão da revisão atual gerada na hora.")
        ctx = mudancas.contexto_apresentacao(raiz, b, historico)
        doc = historico.get("canvas")
        if not doc or apresentacao.situacao(doc, ctx["revisao"], ctx["hash"]) != "atual":
            aviso = aviso or "Sem canvas publicado para esta revisão: visão gerada na hora (não vale para aprovação)."
            doc = apresentacao.gerar(ctx["contrato"], ctx["revisao"], ctx["hash"],
                                     [n["id"] for n in ctx["grafo"]["nos"]])
        resolvido = apresentacao.resolver(doc, ctx)
    resolvido.update(id=cid, revisao=lida)
    estado = c["estado"]
    return {"id": cid, "titulo": ctx["contrato"]["titulo"], "objetivo": ctx["contrato"]["objetivo"],
            "escopo": ctx["contrato"]["escopo"], "estado": estado["estado"], "revisao": lida, "revisaoAtual": atual,
            "revisoes": c["manifesto"]["revisoes"], "apresentacao": situacao, "aviso": aviso, "canvas": resolvido,
            "tarefas": {"total": len(ctx["contrato"]["tarefas"]), "concluidas": sum(
                estado["tarefas"].get(t["id"], {}).get("status") == "concluida"
                for t in ctx["contrato"]["tarefas"])},
            "aprovacao": estado.get("aprovacao"), "verificacao": estado.get("verificacao"),
            "verificacaoDesatualizada": estado["estado"] == "verificada"
            and not ctx["conformidade"]["verificavel"],
            "bloqueios": sum(x["bloqueia"] for x in ctx.get("conflitos", [])),
            "historico": estado.get("historico", [])[-50:]}


def validar(raiz, p):
    return mudancas.validar(raiz, _exigir(p, "id")[0])


def simular(raiz, p):
    return mudancas.simulacao(raiz, _exigir(p, "id")[0])


def impacto_de(raiz, p):
    cid, = _exigir(p, "id")
    b = repo.base(raiz)
    with arquivos.leitura(b):
        c = repo.ler_change(b, cid)
        grafo = armazenamento.carregar(raiz)
        specs = mudancas.specs_efetivas(b, c["contrato"])
        rastreio = repo.ler_registro(b, "rastreabilidade", {})
    profundidade = p.get("profundidade")
    if profundidade is None:
        schema = armazenamento.carregar_schema(raiz)
        profundidade = (schema.get("impacto") or {}).get("profundidade")
    return impacto.analisar(c["contrato"], c["estado"]["revisao"], c["estado"]["hash"], specs, grafo, rastreio,
                            profundidade, raiz)


def conflitos(raiz, p):
    cid, = _exigir(p, "id")
    b = repo.base(raiz)
    with arquivos.leitura(b):
        c = repo.ler_change(b, cid)
        itens = mudancas.conflitos_de(b, c, mudancas.specs_efetivas(b, c["contrato"]))
    return {"id": cid, "revisao": c["estado"]["revisao"], "conflitos": itens,
            "bloqueada": any(x["bloqueia"] for x in itens)}


def conformidade_de(raiz, p):
    cid, = _exigir(p, "id")
    b = repo.base(raiz)
    with arquivos.leitura(b):
        c = repo.ler_change(b, cid)
        return conformidade.matriz(raiz, c["contrato"], c["estado"])


def drift(raiz, p=None):
    """Divergências das specs vigentes; com `registrar`, guarda o relatório (as specs nunca mudam)."""
    p = p or {}
    b = repo.base(raiz)
    with arquivos.leitura(b):
        specs = repo.ler_specs(b)
        rastreio = repo.ler_registro(b, "rastreabilidade", {})
        grafo = armazenamento.carregar(raiz)
    r = conformidade.drift(raiz, specs, rastreio, grafo)
    r["em"] = ciclo.formatar(ciclo.agora_dt())
    if p.get("registrar"):
        pedido = mudancas.Pedido(raiz, p.get("por"), p.get("sessao"))
        with arquivos.transacao(b) as lote:
            repo.gravar_registro(lote, "drift", dict(r, por=pedido.por, sessao=pedido.sessao))
        r["registrado"] = True
    return r


def spec_listar(raiz, p=None):
    b = repo.base(raiz)
    with arquivos.leitura(b):
        specs = repo.ler_specs(b)
        autoridade = repo.ler_registro(b, "autoridade", None)
    return {"autoridade": "kg" if autoridade and autoridade.get("ativo") else "em-transicao" if specs else "nenhuma",
            "specs": [{"capacidade": cap, "revisao": s["revisao"], "proposito": s.get("proposito", ""),
                       "requisitos": [{"id": r["id"], "nome": r["nome"], "revisao": r["revisao"]}
                                      for r in s["requisitos"]], "removidos": len(s["removidos"])}
                      for cap, s in sorted(specs.items())]}


def spec_obter(raiz, p):
    cap, = _exigir(p, "capacidade")
    modelo.conferir_capacidade(cap)
    b = repo.base(raiz)
    with arquivos.leitura(b):
        spec = repo.ler_spec(b, cap)
        rastreio = repo.ler_registro(b, "rastreabilidade", {})
        if spec is None:
            raise ErroNorma("SPEC_INEXISTENTE", f"não há especificação vigente para {cap}", "capacidade",
                            "Veja kg spec listar")
    if p.get("requisito"):
        r = modelo.requisito_de(spec, p["requisito"])
        if r is None:
            raise ErroNorma("REQUISITO_INEXISTENTE", f"requisito inexistente: {cap}#{p['requisito']}", "requisito",
                            "Requisitos: " + ", ".join(x["id"] for x in spec["requisitos"][:20]))
        dados = dict(r, capacidade=cap, rastreio=rastreio.get(modelo.ref_requisito(cap, r["id"])),
                     historico=[dict(h, operacoes=[o for o in h["operacoes"] if o["requisito"] == r["id"]])
                                for h in spec["historico"] if any(o["requisito"] == r["id"] for o in h["operacoes"])])
        return {"capacidade": cap, "toon": toon.codificar(dados)} if p.get("formato") == "toon" else dados
    if p.get("formato") == "toon":
        return {"capacidade": cap, "revisao": spec["revisao"], "toon": toon.codificar(spec)}
    return spec


def especificacoes_do_no(raiz, no_id):
    """Requisitos vigentes que citam o nó (para `kg mostrar`); vazio quando o projeto não tem specs."""
    b = repo.base(raiz)
    if not (b / "specs").is_dir():
        return []
    with arquivos.leitura(b):
        specs = repo.ler_specs(b)
    return [{"requisito": modelo.ref_requisito(cap, r["id"]), "nome": r["nome"], "revisao": r["revisao"]}
            for cap, s in sorted(specs.items()) for r in s["requisitos"] if no_id in r.get("nos", [])]


# ------------------------------------------------------------------ escrita

@_escrita
def criar(raiz, p):
    contrato, = _exigir(p, "contrato")
    return mudancas.criar(raiz, contrato, p.get("canvas"), p.get("classificacoes"), simular=bool(p.get("simular")),
                          **_quem(p))


@_escrita
def revisar(raiz, p):
    cid, contrato = _exigir(p, "id", "contrato")
    return mudancas.revisar(raiz, cid, contrato, p.get("revisao"), p.get("canvas"), p.get("classificacoes"),
                            nota=p.get("nota"), **_quem(p))


@_escrita
def publicar_canvas(raiz, p):
    cid, = _exigir(p, "id")
    doc = p.get("canvas")
    if p.get("narrativa") is not None:
        if doc is not None:
            raise ErroNorma("ARGUMENTO_INVALIDO", "envie canvas ou narrativa, não os dois", "narrativa")
        b = repo.base(raiz)
        with arquivos.leitura(b):
            c = repo.ler_change(b, cid)
            nos = [n["id"] for n in armazenamento.carregar(raiz)["nos"]]
        doc = apresentacao.gerar(c["contrato"], c["estado"]["revisao"], c["estado"]["hash"], nos, p["narrativa"])
        p = dict(p, canvasBase=p.get("canvasBase") or c["manifesto"].get("canvas", {}).get("conteudo"))
    return mudancas.publicar_canvas(raiz, cid, p.get("revisao"), doc, p.get("canvasBase"), **_quem(p))


@_escrita
def propor(raiz, p):
    return mudancas.propor(raiz, _exigir(p, "id")[0], p.get("revisao"), **_quem(p))


@_escrita
def aprovar(raiz, p):
    return mudancas.aprovar(raiz, _exigir(p, "id")[0], p.get("revisao"), p.get("aprovadoPor"), p.get("confirmacao"),
                            **_quem(p))


@_escrita
def iniciar(raiz, p):
    return mudancas.iniciar(raiz, _exigir(p, "id")[0], p.get("revisao"), **_quem(p))


@_escrita
def tarefa(raiz, p):
    cid, tid, status = _exigir(p, "id", "tarefa", "status")
    return mudancas.atualizar_tarefa(raiz, cid, tid, status, p.get("revisao"), p.get("nota"), **_quem(p))


@_escrita
def fase(raiz, p):
    cid, = _exigir(p, "id")
    if "fase" not in p:
        raise ErroNorma("ARGUMENTO_AUSENTE", "informe 'fase' ({id, nome?}, ou null para remover)", "fase")
    return mudancas.definir_fase(raiz, cid, p["fase"], **_quem(p))


@_escrita
def classificar(raiz, p):
    cid, tid, nivel, motivo = _exigir(p, "id", "tarefa", "nivel", "motivo")
    return mudancas.reclassificar(raiz, cid, tid, nivel, motivo, p.get("revisao"), p.get("aprovadoPor"),
                                  p.get("confirmacao"), **_quem(p))


@_escrita
def evidencia(raiz, p):
    cid, = _exigir(p, "id")
    dados = p.get("evidencia") or {k: p[k] for k in ("cenario", "tipo", "resultado", "ambiente", "comando", "saida",
                                                       "fontes", "justificativa", "commit", "tarefa", "aprovadoPor",
                                                       "confirmacao") if p.get(k) is not None}
    return mudancas.registrar_evidencia(raiz, cid, p.get("revisao"), dados, **_quem(p))


@_escrita
def verificar(raiz, p):
    return mudancas.verificar(raiz, _exigir(p, "id")[0], p.get("revisao"), **_quem(p))


@_escrita
def arquivar(raiz, p):
    return mudancas.arquivar(raiz, _exigir(p, "id")[0], p.get("revisao"), **_quem(p))


@_escrita
def cancelar(raiz, p):
    cid, motivo = _exigir(p, "id", "motivo")
    return mudancas.cancelar(raiz, cid, motivo, **_quem(p))


@_escrita
def rebase(raiz, p):
    cid, = _exigir(p, "id")
    return mudancas.rebase(raiz, cid, p.get("revisao"), p.get("resolucoes"), p.get("canvas"), **_quem(p))


@_escrita
def resolver_conflito(raiz, p):
    cid, conflito, precedente, justificativa = _exigir(p, "id", "conflito", "precedente", "justificativa")
    return mudancas.resolver_conflito(raiz, cid, conflito, precedente, justificativa, p.get("aprovadoPor"),
                                      p.get("confirmacao"), **_quem(p))


# ------------------------------------------------------------------ orquestração

def plano(raiz, p):
    cid, harness = _exigir(p, "id", "harness")
    return orquestracao.plano(raiz, cid, harness, p.get("projeto"))


@_escrita
def despachar(raiz, p):
    cid, tid, harness = _exigir(p, "id", "tarefa", "harness")
    return orquestracao.despachar(raiz, cid, tid, harness, p.get("revisao"), p.get("projeto"),
                                  minutos=p.get("minutos") or orquestracao.LEASE_MINUTOS, **_quem(p))


@_escrita
def resultado(raiz, p):
    cid, tid, lease, res = _exigir(p, "id", "tarefa", "lease", "resultado")
    return orquestracao.resultado(raiz, cid, tid, lease, res, p.get("causa"), p.get("configuracaoEfetiva"),
                                  p.get("evidencias"), p.get("resumo"), p.get("aceitarDivergencia"),
                                  **_quem(p))


@_escrita
def retomar(raiz, p):
    return orquestracao.retomar(raiz, _exigir(p, "id")[0], bool(p.get("assumir")), **_quem(p))


@_escrita
def reconciliar(raiz, p):
    cid, tid, decisao, observado = _exigir(p, "id", "tarefa", "decisao", "observado")
    return orquestracao.reconciliar(raiz, cid, tid, decisao, observado, p.get("revisao"), p.get("evidencias"),
                                    **_quem(p))
