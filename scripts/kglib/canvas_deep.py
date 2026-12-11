"""Documentação profunda: coleções índice + páginas N1/N2/N3 (spec conhecimento-canvas/documentacao-profunda).

O envelope `documentacao` é validado como campo de topo do canvas. As regras que dependem de outros arquivos (páginas,
índice, fontes com hash) rodam no gancho de gravação; o estado efetivo é calculado na leitura.
"""

from . import canvas_dsl as d
from .canvas_dsl import ErroDSL, em, invalido

ETAPAS = ("descoberta", "pesquisa", "modelagem", "narrativa", "visual", "composicao", "revisao")
NATUREZAS = ("observada", "inferida", "incerta", "hipotetica")
VERIFICACOES = ("estrutural", "tecnica", "editorial", "navegador")
NOME_NIVEL = {1: "N1 fundamentos", 2: "N2 funcionamento", 3: "N3 implementação"}
ID_CANVAS = d.texto(80, linha=True)


def _id_canvas(v, c, ctx):
    ID_CANVAS(v, c, ctx)
    from .canvas import ID_CANVAS as rx
    if not rx.match(v):
        invalido(c, f"id de canvas inválido: {v!r}", "Use o id kebab-case do canvas da página")


ALVO = d.objeto({}, {"pagina": d.ident(), "indice": d.booleano(), "secao": d.ident(), "bloco": d.ident()})
IDS = lambda maximo=64: d.lista(d.ident(), 0, maximo, unicos=True)  # noqa: E731

ESQUEMA_INDICE = d.objeto({
    "versao": d.inteiro(1, 1), "papel": d.enum("indice"), "estado": d.enum("rascunho", "revisado"),
    "pedido": d.objeto({"resumo": d.texto(1000), "perguntas": d.lista(d.objeto({"id": d.ident(), "texto": d.texto(300)}), 1, 24)},
                       {"publico": d.texto(300), "escopo": d.texto(600), "restricoes": d.lista(d.texto(300), 0, 24)}),
    "etapas": d.lista(d.objeto({"id": d.enum(*ETAPAS), "estado": d.enum("pendente", "concluida", "bloqueada")},
                               {"resumo": d.texto(1000), "lacunas": d.lista(d.texto(300), 0, 24)}), 7, 7),
    "capitulos": d.lista(d.objeto({"id": d.ident(), "titulo": d.texto(200)}, {"objetivo": d.texto(600)}), 1, 24),
    "paginas": d.lista(d.objeto({"id": d.ident(), "canvas": _id_canvas, "capitulo": d.ident(), "nivel": d.inteiro(1, 3),
                                 "titulo": d.texto(200)}, {"objetivo": d.texto(600)}), 0, 64),
}, {
    "fontes": d.lista(d.objeto({"id": d.ident(), "fonte": lambda v, c, ctx: None, "examinada": d.booleano()}), 0, 256),
    "alegacoes": d.lista(d.objeto({"id": d.ident(), "texto": d.texto(1000), "natureza": d.enum(*NATUREZAS)},
                                  {"fontes": IDS(), "base": IDS(), "nos": d.lista(d.id_no(), 0, 32, unicos=True),
                                   "justificativa": d.texto(1000), "lacuna": d.texto(600), "destinos": d.lista(ALVO, 0, 32)}), 0, 512),
    "conceitos": d.lista(d.objeto({"id": d.ident(), "rotulo": d.texto(200)},
                                  {"alegacoes": IDS(), "prerequisitos": IDS(), "destinos": d.lista(ALVO, 0, 32)}), 0, 256),
    "ligacoes": d.lista(d.objeto({"id": d.ident(), "de": ALVO, "para": ALVO,
                                  "tipo": d.enum("aprofundar", "resumir", "relacionado", "prerequisito")}), 0, 512),
    "cobertura": d.lista(d.objeto({"pergunta": d.ident(), "destinos": d.lista(ALVO, 0, 32)}, {"lacuna": d.texto(600)}), 0, 24),
    "revisao": d.objeto({}, {
        "verificacoes": d.lista(d.objeto({"tipo": d.enum(*VERIFICACOES), "estado": d.enum("aprovada", "reprovada", "nao-executada")},
                                         {"por": d.texto(80), "resumo": d.texto(1000)}), 0, 4),
        "achados": d.lista(d.objeto({"id": d.ident(), "severidade": d.enum("bloqueante", "aviso"), "motivo": d.texto(1000),
                                     "estado": d.enum("aberto", "resolvido")},
                                    {"alvo": ALVO, "resolucao": d.texto(1000)}), 0, 128)}),
    "registro": lambda v, c, ctx: None,  # atribuído pelo kg na revisão; o valor enviado é ignorado
})

ESQUEMA_PAGINA = d.objeto({"versao": d.inteiro(1, 1), "papel": d.enum("pagina"), "indice": _id_canvas, "pagina": d.ident(),
                           "nivel": d.inteiro(1, 3)})


def _alvo(a, c, paginas):
    if ("pagina" in a) == bool(a.get("indice")):
        invalido(c, "destino precisa de 'pagina' ou de 'indice': true (um dos dois)", "Ex.: {\"pagina\":\"n2\",\"secao\":\"fluxo\"}")
    if "pagina" in a and a["pagina"] not in paginas:
        invalido(em(c, "pagina"), f"página inexistente no plano: {a['pagina']}", "Use o id de uma página de 'paginas'",
                 "DSL_REFERENCIA_INVALIDA")


def _refs(lista, c, validos, rotulo):
    for i, x in enumerate(lista):
        if x not in validos:
            invalido(em(c, i), f"{rotulo} inexistente: {x}", f"Declare o {rotulo} antes de citá-lo", "DSL_REFERENCIA_INVALIDA")


def _indice(v, c, ctx):
    ESQUEMA_INDICE(v, c, ctx)
    for campo in ("capitulos", "paginas", "fontes", "alegacoes", "conceitos", "ligacoes"):
        d.ids_unicos(v.get(campo, []), em(c, campo), rotulo=f"id em {campo}")
    d.ids_unicos(v["pedido"]["perguntas"], em(em(c, "pedido"), "perguntas"), rotulo="id de pergunta")
    d.ids_unicos(v["paginas"], em(c, "paginas"), campo="canvas", rotulo="canvas de página")
    etapas = [e["id"] for e in v["etapas"]]
    if sorted(etapas) != sorted(ETAPAS):
        invalido(em(c, "etapas"), "as etapas precisam ser as 7, uma de cada", "Etapas: " + ", ".join(ETAPAS))
    caps = {x["id"] for x in v["capitulos"]}
    pags = {x["id"] for x in v["paginas"]}
    fontes = {f["id"]: f for f in v.get("fontes", [])}
    alegs = {a["id"] for a in v.get("alegacoes", [])}
    conceitos = {x["id"] for x in v.get("conceitos", [])}
    pergs = {p["id"] for p in v["pedido"]["perguntas"]}
    for i, p in enumerate(v["paginas"]):
        if p["capitulo"] not in caps:
            invalido(em(em(em(c, "paginas"), i), "capitulo"), f"capítulo inexistente: {p['capitulo']}", "Use o id de um capítulo",
                     "DSL_REFERENCIA_INVALIDA")
    for i, a in enumerate(v.get("alegacoes", [])):
        ca = em(em(c, "alegacoes"), i)
        _refs(a.get("fontes", []), em(ca, "fontes"), fontes, "fonte")
        _refs(a.get("base", []), em(ca, "base"), alegs - {a["id"]}, "alegação")
        for k, alvo in enumerate(a.get("destinos", [])):
            _alvo(alvo, em(em(ca, "destinos"), k), pags)
        nat = a["natureza"]
        if nat == "observada" and not (any(fontes[f].get("examinada") for f in a.get("fontes", [])) or a.get("nos")):
            invalido(ca, f"alegação observada sem evidência: {a['id']}",
                     "Cite uma fonte examinada ou um nó do grafo, ou rebaixe para 'inferida' ou 'incerta'")
        if nat == "inferida" and not (a.get("base") or a.get("justificativa")):
            invalido(ca, f"inferência sem base: {a['id']}", "Informe 'base' (outras alegações) ou 'justificativa'")
        if nat in ("incerta", "hipotetica") and not (a.get("lacuna") or a.get("justificativa")):
            invalido(ca, f"alegação {nat} sem lacuna: {a['id']}", "Diga o que falta saber em 'lacuna' ou explique em 'justificativa'")
    for i, x in enumerate(v.get("conceitos", [])):
        cx = em(em(c, "conceitos"), i)
        _refs(x.get("alegacoes", []), em(cx, "alegacoes"), alegs, "alegação")
        _refs(x.get("prerequisitos", []), em(cx, "prerequisitos"), conceitos - {x["id"]}, "conceito")
        for k, alvo in enumerate(x.get("destinos", [])):
            _alvo(alvo, em(em(cx, "destinos"), k), pags)
    for i, lig in enumerate(v.get("ligacoes", [])):
        _alvo(lig["de"], em(em(em(c, "ligacoes"), i), "de"), pags)
        _alvo(lig["para"], em(em(em(c, "ligacoes"), i), "para"), pags)
    for i, cob in enumerate(v.get("cobertura", [])):
        cc = em(em(c, "cobertura"), i)
        if cob["pergunta"] not in pergs:
            invalido(em(cc, "pergunta"), f"pergunta inexistente: {cob['pergunta']}", "Use o id de uma pergunta do pedido",
                     "DSL_REFERENCIA_INVALIDA")
        for k, alvo in enumerate(cob["destinos"]):
            _alvo(alvo, em(em(cc, "destinos"), k), pags)
    for i, a in enumerate(v.get("revisao", {}).get("achados", [])):
        if "alvo" in a:
            _alvo(a["alvo"], em(em(em(em(c, "revisao"), "achados"), i), "alvo"), pags)
    tipos = [x["tipo"] for x in v.get("revisao", {}).get("verificacoes", [])]
    if len(tipos) != len(set(tipos)):
        invalido(em(em(c, "revisao"), "verificacoes"), "verificação repetida", "Uma entrada por tipo de verificação", "DSL_ID_DUPLICADO")


def _documentacao(v, c, ctx):
    if not isinstance(v, dict) or v.get("papel") not in ("indice", "pagina"):
        invalido(em(c, "papel"), "papel inválido", "Use 'indice' ou 'pagina'")
    (_indice if v["papel"] == "indice" else ESQUEMA_PAGINA)(v, c, ctx)


d.CAMPOS_TOPO["documentacao"] = _documentacao


# ------------------------------------------------------------------ regras que dependem de outros arquivos

def _sem_registro(doc):
    dd = doc.get("documentacao")
    return {k: v for k, v in dd.items() if k != "registro"} if isinstance(dd, dict) else dd


def faltas_revisao(raiz, doc):
    """O que impede o índice de ser revisado (lista vazia = pode revisar)."""
    from . import canvas
    dd = doc["documentacao"]
    faltas = [f"etapa {e['id']} está {e['estado']}" for e in dd["etapas"] if e["estado"] != "concluida"]
    verif = {x["tipo"]: x["estado"] for x in dd.get("revisao", {}).get("verificacoes", [])}
    faltas += [f"verificação {t} {verif.get(t, 'nao-executada').replace('nao-executada', 'não executada')}"
               for t in VERIFICACOES if verif.get(t) != "aprovada"]
    faltas += [f"achado bloqueante aberto: {a['id']}" for a in dd.get("revisao", {}).get("achados", [])
               if a["severidade"] == "bloqueante" and a["estado"] == "aberto"]
    niveis = set()
    for p in dd["paginas"]:
        try:
            pag = canvas.ler(raiz, p["canvas"])
        except ErroDSL:
            faltas.append(f"página {p['id']} não existe (canvas {p['canvas']})")
            continue
        pd = pag.get("documentacao") or {}
        if pd.get("papel") != "pagina" or pd.get("indice") != doc["id"] or pd.get("pagina") != p["id"]:
            faltas.append(f"o canvas {p['canvas']} não aponta para este índice como página {p['id']}")
        elif pd.get("nivel") != p["nivel"]:
            faltas.append(f"a página {p['id']} tem nível {pd.get('nivel')} e o plano diz {p['nivel']}")
        else:
            niveis.add(p["nivel"])
    faltas += [f"nenhuma página {NOME_NIVEL[n]}" for n in (1, 2, 3) if n not in niveis]
    return faltas


def antes_de_gravar(raiz, schema, doc, anterior, agora, patch=None):
    """Normaliza fontes do índice, confere páginas e aplica a transição rascunho → revisado."""
    from . import canvas, ciclo
    dd = doc.get("documentacao")
    if not isinstance(dd, dict):
        return
    if dd["papel"] == "pagina":
        try:
            idx = canvas.ler(raiz, dd["indice"])
        except ErroDSL:
            raise ErroDSL("DSL_REFERENCIA_INVALIDA", f"índice inexistente: {dd['indice']}", "documentacao.indice",
                          "Crie o índice (papel 'indice') antes das páginas")
        di = idx.get("documentacao") or {}
        if di.get("papel") != "indice":
            raise ErroDSL("DSL_REFERENCIA_INVALIDA", f"o canvas {dd['indice']} não é um índice deep", "documentacao.indice")
        if dd["pagina"] not in {p["id"] for p in di.get("paginas", [])}:
            raise ErroDSL("DSL_REFERENCIA_INVALIDA", f"página {dd['pagina']} não está no plano do índice", "documentacao.pagina",
                          "Acrescente a página em 'paginas' do índice antes de criá-la")
        return
    # um patch que traz `documentacao` é uma nova submissão (refaz fontes e, se 'revisado', a revisão)
    mudou = anterior is None or "documentacao" in (patch or {})
    if not mudou:
        if anterior and "registro" in (anterior.get("documentacao") or {}):
            dd["registro"] = anterior["documentacao"]["registro"]
        return
    for i, f in enumerate(dd.get("fontes", [])):
        try:
            f["fonte"] = canvas._normalizar_fontes(raiz, [f["fonte"]])[0]
        except ErroDSL as e:
            raise ErroDSL(e.codigo, e.mensagem, f"documentacao.fontes[{i}].fonte", e.dica)
    dd.pop("registro", None)
    if dd["estado"] != "revisado":
        return
    if anterior is None:
        raise ErroDSL("DEEP_REVISAO_INCOMPLETA", "o índice nasce como rascunho", "documentacao.estado",
                      "Crie com estado 'rascunho' e revise depois, com as páginas e verificações prontas")
    faltas = faltas_revisao(raiz, doc)
    if faltas:
        raise ErroDSL("DEEP_REVISAO_INCOMPLETA", "a coleção ainda não pode ser revisada: " + "; ".join(faltas),
                      "documentacao.estado", "Resolva os itens e envie de novo com estado 'revisado'")
    dd["registro"] = {"revisadoEm": ciclo.formatar(agora), "revisaoIndice": anterior["revisao"] + 1,
                      "paginas": {p["canvas"]: canvas.ler(raiz, p["canvas"])["revisao"] for p in dd["paginas"]}}


def estado_efetivo(doc, todos_docs):
    dd = doc.get("documentacao") or {}
    if dd.get("papel") != "indice":
        return None
    reg = dd.get("registro")
    if dd.get("estado") != "revisado" or not reg:
        return "rascunho"
    if reg.get("revisaoIndice") != doc.get("revisao") or doc.get("estado") == "desatualizado":
        return "revisao-desatualizada"
    por_id = {x["id"]: x for x in todos_docs or []}
    for cid, rev in reg.get("paginas", {}).items():
        p = por_id.get(cid)
        if not p or p.get("revisao") != rev or p.get("estado") == "desatualizado":
            return "revisao-desatualizada"
    return "revisado"


def resumo_extra(r, doc, todos_docs):
    dd = doc.get("documentacao")
    if not isinstance(dd, dict):
        return
    r["papelDeep"] = dd.get("papel")
    if dd.get("papel") == "indice":
        if todos_docs is None:
            from . import canvas
            todos_docs = []
            try:
                todos_docs = canvas.todos(None)
            except Exception:  # noqa: BLE001 — resumo nunca falha por causa das páginas
                pass
        r["estadoDeep"] = estado_efetivo(doc, todos_docs)
        r["paginasDeep"] = len(dd.get("paginas", []))
    else:
        r["indiceDeep"] = dd.get("indice")
        r["nivelDeep"] = dd.get("nivel")
        r["paginaDeep"] = dd.get("pagina")


def relatorio(raiz, cid):
    from . import canvas
    doc = canvas.ler(raiz, cid)
    dd = doc.get("documentacao") or {}
    if dd.get("papel") != "indice":
        raise ErroDSL("DEEP_NAO_E_INDICE", f"o canvas {cid} não é um índice deep", "documentacao.papel",
                      "Use o id do índice da coleção" + (f" ({dd.get('indice')})" if dd.get("indice") else ""))
    todos_docs = canvas.todos(raiz)
    por_id = {x["id"]: x for x in todos_docs}
    reg = dd.get("registro") or {}
    paginas = []
    for p in dd["paginas"]:
        pag = por_id.get(p["canvas"])
        paginas.append({**p, "existe": bool(pag), "revisao": pag["revisao"] if pag else None,
                        "estado": pag.get("estado", "atual") if pag else None,
                        "revisadaEm": reg.get("paginas", {}).get(p["canvas"])})
    naturezas = {n: 0 for n in NATUREZAS}
    for a in dd.get("alegacoes", []):
        naturezas[a["natureza"]] += 1
    faltas = faltas_revisao(raiz, doc)
    return {
        "id": cid, "titulo": doc["titulo"], "revisao": doc["revisao"], "estado": dd["estado"],
        "estadoEfetivo": estado_efetivo(doc, todos_docs),
        "etapas": [{"id": e["id"], "estado": e["estado"], "lacunas": e.get("lacunas", [])} for e in dd["etapas"]],
        "paginas": paginas, "faltando": [p["id"] for p in paginas if not p["existe"]],
        "porNivel": {str(n): [p["id"] for p in paginas if p["nivel"] == n] for n in (1, 2, 3)},
        "cobertura": [{"pergunta": c["pergunta"], "destinos": len(c["destinos"]), "lacuna": c.get("lacuna")}
                      for c in dd.get("cobertura", [])],
        "perguntasSemCobertura": [q["id"] for q in dd["pedido"]["perguntas"]
                                  if q["id"] not in {c["pergunta"] for c in dd.get("cobertura", []) if c["destinos"]}],
        "achadosAbertos": [a for a in dd.get("revisao", {}).get("achados", []) if a["estado"] == "aberto"],
        "alegacoesPorNatureza": naturezas,
        "podeRevisar": not faltas, "faltasParaRevisar": faltas,
    }
