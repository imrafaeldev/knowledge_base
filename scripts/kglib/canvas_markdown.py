"""Conversão do canvas em Markdown (spec conhecimento-canvas/armazenamento, "Canvas em Markdown").

Percorre a DSL já validada, não o HTML renderizado, e é determinística: o mesmo canvas gera sempre o mesmo texto. Blocos de
texto viram o Markdown equivalente; blocos visuais, diagramas e recortes do grafo viram o equivalente textual (entidades e
relações em lista, dados de gráfico em tabela com a unidade, etapas numeradas), sempre com a procedência de cada item e um
link para o visualizador. O resultado nunca contém HTML: o `<` que abriria uma tag é escapado fora de blocos de código.
O leitor usa esta mesma conversão pela rota `/canvas/<id>.md`, então pessoas e agentes recebem o mesmo texto.
"""

import math
import re
from urllib.parse import quote, urlsplit

from . import ErroKG
from .canvas_dsl import TIPOS_BLOCO, ErroDSL
from .canvas_visuais import PADROES

BASE_PADRAO = "http://127.0.0.1:8765/"
_BASE_PROIBIDOS = re.compile(r"[\s()<>\"'`\\]")


def validar_base(base):
    """URL do visualizador usada nos links: http(s) com host e sem caracteres que quebrariam um link Markdown."""
    if base is None or base == "":
        return BASE_PADRAO
    try:
        partes = urlsplit(base)
        porta_ok = partes.port is None or partes.port > 0
    except ValueError:
        porta_ok = False
        partes = None
    # colchetes só envolvem o host IPv6 (http://[::1]:8765/); em qualquer outro lugar quebrariam um link Markdown
    sem_host = base.replace(f"[{partes.hostname}]", "", 1) if partes and partes.hostname and ":" in partes.hostname else base
    if not (partes and porta_ok and partes.scheme in ("http", "https") and partes.hostname) \
            or _BASE_PROIBIDOS.search(base) or re.search(r"[\[\]]", sem_host):
        raise ErroDSL("CANVAS_BASE_INVALIDA", f"URL do visualizador inválida: {base!r}", "base_url",
                      "Use uma URL http(s) com host, sem espaços nem ()<>[] (colchetes só no host IPv6), como http://127.0.0.1:8765/")
    return base
NOME_PROC = {"verificado": "verificado", "inferido": "inferido", "hipotetico": "hipotético"}

# abertura de tag (com as barras invertidas que a antecedem); autolinks `<https://…>` não são HTML e ficam
_TAG = re.compile(r"(\\*)<(?!(?:https?://|mailto:)[^\s<>]+>)(?=[A-Za-z/!?])")
_CERCA = re.compile(r"^ {0,3}(?:(`{3,})[^`]*|(~{3,}.*))$")  # cerca de crases não aceita crase na info string


# ------------------------------------------------------------------ texto

def _escapar_tags(trecho):
    # cada barra que antecede o `<` é escapada também, senão `\\<b>` voltaria a ser uma tag
    return _TAG.sub(lambda m: "\\\\" * len(m.group(1)) + "\\<", trecho)


def _partes_inline(linha):
    """Divide uma linha em (texto, é_código): código inline é uma sequência de crases e a próxima de igual comprimento;
    crase precedida de `\\` (número ímpar de barras) é literal."""
    partes, i, ini, n = [], 0, 0, len(linha)
    while i < n:
        c = linha[i]
        if c == "\\":
            i += 2
            continue
        if c != "`":
            i += 1
            continue
        j = i
        while j < n and linha[j] == "`":
            j += 1
        tam, k, fim = j - i, j, None
        while k < n:
            if linha[k] != "`":
                k += 1
                continue
            m = k
            while m < n and linha[m] == "`":
                m += 1
            if m - k == tam:
                fim = m
                break
            k = m
        if fim is None:
            i = j
            continue
        if i > ini:
            partes.append((linha[ini:i], False))
        partes.append((linha[i:fim], True))
        i = ini = fim
    if ini < n:
        partes.append((linha[ini:], False))
    return partes


def _fecha_cerca(linha, cerca):
    """A linha fecha a cerca aberta? (até 3 espaços, as mesmas marcas em número igual ou maior, nada além de espaços)."""
    m = re.match(r"^ {0,3}(" + re.escape(cerca[0]) + r"{" + str(len(cerca)) + r",})[ \t]*$", linha)
    return bool(m)


def _escapar_paragrafo(linhas):
    return "".join(t if cod else _escapar_tags(t) for t, cod in _partes_inline("\n".join(linhas)))


def _sem_html(texto, cercas=True, primeira_linha_solta=False):
    """Escapa todo `<` que abriria uma tag, com uma regra conservadora. Só ficam isentos: cercas válidas (crases sem crase na
    info string, ou til) abertas no início da linha, com até 3 espaços, até a cerca de fechamento (ou o fim do texto, onde é fechada); e trechos
    de código inline casados dentro do parágrafo (linhas até uma linha em branco). Código indentado NÃO é isento: o `<` dele é
    escapado (aparece uma barra, mas nunca HTML)."""
    saida, paragrafo, cerca = [], [], None

    def despejar():
        if paragrafo:
            saida.append(_escapar_paragrafo(paragrafo))
            paragrafo.clear()

    for i, linha in enumerate(str(texto).split("\n")):
        if cerca is not None:
            if _fecha_cerca(linha, cerca):
                cerca = None
            saida.append(linha)
            continue
        m = _CERCA.match(linha) if cercas and not (primeira_linha_solta and i == 0) else None
        if m:
            despejar()
            cerca = m.group(1) or re.match(r"~+", m.group(2)).group(0)
            saida.append(linha)
        elif not linha.strip():
            despejar()
            saida.append(linha)
        else:
            paragrafo.append(linha)
    despejar()
    if cerca is not None:  # cerca sem fechamento: fecha-a aqui, para não engolir o que vem depois no documento
        saida.append(cerca)
    return "\n".join(saida)


def _t(valor):
    """Texto de uma linha só (títulos, rótulos, itens): sem quebras e sem HTML."""
    return _sem_html(" ".join(str(valor).split()), cercas=False)  # nunca começa uma linha do Markdown: não há cerca


def _celula(valor):
    return _t(valor).replace("|", "\\|")


def _num(v):
    if isinstance(v, bool) or not isinstance(v, (int, float)):
        return _t(v)
    if isinstance(v, float) and v == int(v) and abs(v) < 1e15:
        return str(int(v))
    return f"{v:.10g}"


def _indentar(texto, prefixo="  "):
    return "\n".join((prefixo + l) if l.strip() else l for l in texto.split("\n"))


def _tabela(colunas, linhas):
    saida = ["| " + " | ".join(_celula(c) for c in colunas) + " |", "|" + "|".join(" --- " for _ in colunas) + "|"]
    for l in linhas:
        l = list(l) + [""] * (len(colunas) - len(l))
        saida.append("| " + " | ".join(_celula(c) for c in l) + " |")
    return "\n".join(saida)


def _proc(x):
    p = x.get("procedencia") if isinstance(x, dict) else None
    return f" _({NOME_PROC.get(p, p)})_" if p else ""


def _cerca(codigo, linguagem=""):
    n = max([2] + [len(m) for m in re.findall(r"`+", codigo)]) + 1
    c = "`" * n
    ling = re.sub(r"[^A-Za-z0-9_+.-]", "", str(linguagem or ""))  # a linguagem não pode quebrar a cerca
    return f"{c}{ling}\n{codigo}\n{c}"


def _cod(texto):
    """Trecho de código inline de uma linha; a cerca de crases cresce além das que o texto tiver."""
    t = " ".join(str(texto).split())
    n = max([0] + [len(m) for m in re.findall(r"`+", t)]) + 1
    return "`" * n + " " + t + " " + "`" * n


# ------------------------------------------------------------------ contexto

class Contexto:
    """Dados de apoio de uma conversão: o canvas, o grafo (opcional) e como montar os links."""

    def __init__(self, doc, base=None, grafo=None, agora=None):
        self.doc = doc
        self.base = validar_base(base).rstrip("/") + "/"
        self.nos = {n["id"]: n for n in (grafo or {}).get("nos", [])}
        self.arestas = (grafo or {}).get("arestas", [])
        self.agora = agora
        self.secao = None

    def link(self, secao=None):
        h = "c=" + quote(self.doc["id"], safe="")
        if secao:
            h += "&secao=" + quote(secao, safe="")
        return f"{self.base}index.html#{h}"

    def titulo_no(self, nid):
        no = self.nos.get(nid)
        return no["titulo"] if no else nid

    def rotulo_no(self, nid):
        return f"{_t(self.titulo_no(nid))} (`{nid}`)"

    def ver(self):
        """Linha de link para o visualizador, na seção em exportação."""
        return f"_[Ver no visualizador]({self.link(self.secao)})_"


# ------------------------------------------------------------------ blocos de texto

def _bloco_markdown(b, ctx):
    return _sem_html(b["texto"].strip("\n"))


def _bloco_cabecalho(b, ctx):
    return "#" * min(6, b.get("nivel", 2) + 2) + " " + _t(b["texto"])


def _bloco_destaque(b, ctx):
    partes = [f"**{_t(b['titulo'])}**"]
    if b.get("subtitulo"):
        partes.append(f"_{_t(b['subtitulo'])}_")
    if b.get("texto"):
        partes.append(_sem_html(b["texto"].strip("\n")))
    return "\n".join("> " + l if l else ">" for l in "\n\n".join(partes).split("\n"))


def _bloco_aviso(b, ctx):
    nome = {"info": "Nota", "sucesso": "Sucesso", "atencao": "Atenção", "perigo": "Perigo"}[b.get("variante", "info")]
    corpo = _sem_html(b["texto"].strip("\n"), primeira_linha_solta=True)  # a 1ª linha vem depois do rótulo: não abre cerca
    primeira, _, resto = corpo.partition("\n")
    linhas = [f"> **{nome}:** {primeira}"]
    if resto:
        linhas += [("> " + l) if l else ">" for l in resto.split("\n")]
    return "\n".join(linhas)


def _bloco_lista(b, ctx):
    if b.get("ordenada"):
        return "\n".join(f"{i}. {_t(t)}" for i, t in enumerate(b["itens"], 1))
    return "\n".join(f"- {_t(t)}" for t in b["itens"])


def _bloco_checklist(b, ctx):
    return "\n".join(f"- [ ] {_t(i['rotulo'])}" + (f" — {_t(i['detalhes'])}" if i.get("detalhes") else "") for i in b["itens"])


def _bloco_tabela(b, ctx):
    t = _tabela(b["colunas"], b["linhas"])
    return (f"_{_t(b['legenda'])}_\n\n" + t) if b.get("legenda") else t


def _bloco_codigo(b, ctx):
    cab = f"{_cod(b['arquivo'])}\n\n" if b.get("arquivo") else ""
    return cab + _cerca(b["codigo"], b.get("linguagem"))


def _bloco_metrica(b, ctx):
    extra = b.get("variacao") or {"alta": "em alta", "baixa": "em baixa", "estavel": "estável"}.get(b.get("tendencia"), "")
    linha = f"- **{_t(b['rotulo'])}:** {_t(b['valor'])}"
    if extra:
        linha += f" ({_t(extra)})"
    if b.get("contexto"):
        linha += f" — {_t(b['contexto'])}"
    return linha


def _bloco_cartoes(b, ctx):
    itens = []
    for it in b["itens"]:
        cab = f"- **{_t(it['titulo'])}**" + (f" ({_t(it['rotulo'])})" if it.get("rotulo") else "")
        partes = [cab]
        if it.get("texto"):
            partes.append(_indentar(_sem_html(it["texto"].strip("\n"))))
        if it.get("no"):
            partes.append("  Nó do grafo: " + ctx.rotulo_no(it["no"]))
        itens.append("\n".join(partes))
    return "\n".join(itens)


def _bloco_etapas(b, ctx):
    itens = []
    for i, it in enumerate(b["itens"], 1):
        pref = f"{i}. "
        corpo = f"{pref}**{_t(it['titulo'])}**"
        if it.get("texto"):
            corpo += "\n" + _indentar(_sem_html(it["texto"].strip("\n")), " " * len(pref))
        itens.append(corpo)
    return "\n".join(itens)


def _bloco_comparacao(b, ctx):
    cols = b["colunas"]
    cab = [c["titulo"] + (" (destaque)" if c.get("destaque") else "") for c in cols]
    linhas = []
    if any(c.get("texto") for c in cols):
        linhas.append([c.get("texto", "") for c in cols])
    for i in range(max(len(c.get("itens", [])) for c in cols)):
        linhas.append([(c.get("itens") or [])[i] if i < len(c.get("itens") or []) else "" for c in cols])
    return _tabela(cab, linhas)


def _blocos_filhos(blocos, ctx):
    return _juntar(blocos, ctx)


def _bloco_abas(b, ctx):
    return "\n\n".join(f"**{_t(a['titulo'])}**\n\n{_blocos_filhos(a['blocos'], ctx)}" for a in b["abas"])


def _bloco_sanfona(b, ctx):
    return "\n\n".join(f"**{_t(i['titulo'])}**\n\n{_blocos_filhos(i['blocos'], ctx)}" for i in b["itens"])


def _arvore(n, nivel=0):
    linha = "  " * nivel + f"- {_t(n['rotulo'])}" + (f" — {_t(n['detalhes'])}" if n.get("detalhes") else "")
    return "\n".join([linha] + [_arvore(f, nivel + 1) for f in n.get("filhos", [])])


def _bloco_arvore(b, ctx):
    return _arvore(b["raiz"])


def _bloco_grade(b, ctx):
    separador = "\n" if all(x["tipo"] == "metrica" for x in b["blocos"]) else "\n\n"
    return separador.join(c for c in (converter_bloco(x, ctx) for x in b["blocos"]) if c)


def _recorte(b, ctx):
    """Nós e arestas do recorte: os citados e vizinhos até a profundidade, pelas relações pedidas (sem obsoletos)."""
    from . import ciclo
    rels = set(b.get("relacoes") or [])

    def ativo(x):
        return "ciclo" not in x or ciclo.status_efetivo(x, ctx.agora) != "obsoleto"

    arestas = [a for a in ctx.arestas if (not rels or a["tipo"] in rels) and ativo(a)]
    ids, fronteira = list(b["nos"]), list(b["nos"])
    for _ in range(b.get("profundidade", 0)):
        prox = []
        for a in arestas:
            for x, y in ((a["origem"], a["destino"]), (a["destino"], a["origem"])):
                if x in fronteira and y not in ids and y in ctx.nos and ativo(ctx.nos[y]):
                    ids.append(y)
                    prox.append(y)
        fronteira = prox
    return ids, [a for a in arestas if a["origem"] in ids and a["destino"] in ids]


def _bloco_grafo(b, ctx):
    ids, arestas = _recorte(b, ctx)
    partes = ["Nós do grafo:\n" + "\n".join(f"- {ctx.rotulo_no(i)}" for i in ids)]
    if arestas:
        partes.append("Relações:\n" + "\n".join(
            f"- {_t(ctx.titulo_no(a['origem']))} → {a['tipo']} → {_t(ctx.titulo_no(a['destino']))}"
            + (f": {_t(a['descricao'])}" if a.get("descricao") else "") for a in arestas))
    return "\n\n".join(partes + [ctx.ver()])


# ------------------------------------------------------------------ diagrama

def _lista_entidades(itens, extra=None):
    linhas = []
    for x in itens:
        linha = f"- **{_t(x['rotulo'])}**" + (f" ({_t(extra(x))})" if extra and extra(x) else "") + _proc(x)
        if x.get("detalhes"):
            linha += f": {_t(x['detalhes'])}"
        linhas.append(linha)
    return "\n".join(linhas)


def _lista_relacoes(rels, nome, rotulo_padrao=None):
    linhas = []
    for r in rels:
        linha = f"- {_t(nome(r['de']))} → {_t(nome(r['para']))}"
        rot = r.get("rotulo") or rotulo_padrao
        if rot:
            linha += f": {_t(rot)}"
        linha += _proc(r)
        if r.get("detalhes"):
            linha += f" — {_t(r['detalhes'])}"
        linhas.append(linha)
    return "\n".join(linhas)


def _bloco_diagrama(b, ctx):
    nome = {n["id"]: n["rotulo"] for n in b["nos"]}
    extra = lambda n: ", ".join(x for x in (n.get("natureza"), n.get("grupo")) if x)  # noqa: E731
    partes = ["Elementos:\n" + _lista_entidades(b["nos"], extra)]
    ligados = [n for n in b["nos"] if n.get("no")]
    if ligados:
        partes.append("Nós do grafo ligados:\n" + "\n".join(f"- {_t(n['rotulo'])}: {ctx.rotulo_no(n['no'])}" for n in ligados))
    if b.get("arestas"):
        partes.append("Conexões:\n" + _lista_relacoes(b["arestas"], nome.get))
    return "\n\n".join(partes + [ctx.ver()])


# ------------------------------------------------------------------ padrões visuais

def _p_anatomia(dd, ctx):
    filhos = {}
    for p in dd["partes"]:
        filhos.setdefault(p.get("pai", ""), []).append(p)

    def desc(p, nivel):
        linha = "  " * nivel + f"- **{_t(p['rotulo'])}**" + _proc(p) + (f": {_t(p['detalhes'])}" if p.get("detalhes") else "")
        return "\n".join([linha] + [desc(f, nivel + 1) for f in filhos.get(p["id"], [])])
    return "\n".join(desc(p, 0) for p in filhos.get("", []))


def _p_matriz(dd, ctx):
    ex, ey = dd["eixos"]["x"], dd["eixos"]["y"]
    t = _tabela(["Item", ex["rotulo"], ey["rotulo"], "Procedência"],
                [[i["rotulo"], f"{i['x']:.2f}", f"{i['y']:.2f}", NOME_PROC.get(i.get("procedencia"), "não declarada")]
                 for i in dd["itens"]])
    escala = (f"Eixo x: {_t(ex['rotulo'])} ({_t(ex['baixo'])} a {_t(ex['alto'])}); "
              f"eixo y: {_t(ey['rotulo'])} ({_t(ey['baixo'])} a {_t(ey['alto'])}). Posições conceituais entre 0 e 1, não medidas.")
    return escala + "\n\n" + t


def _p_maquina(dd, ctx):
    nome = {e["id"]: e["rotulo"] for e in dd["estados"]}
    est = _lista_entidades(dd["estados"], lambda e: "estado inicial" if e.get("inicial") else None)
    tr = [dict(t, rotulo=(f"{t['rotulo']} [{t['condicao']}]" if t.get("condicao") else t["rotulo"])) for t in dd["transicoes"]]
    return "Estados:\n" + est + ("\n\nTransições:\n" + _lista_relacoes(tr, nome.get) if tr else "")


def _p_explodida(dd, ctx):
    saida = []
    for i, c in enumerate(dd["camadas"], 1):
        cab = f"{i}. **{_t(c['rotulo'])}**" + _proc(c) + (f": {_t(c['detalhes'])}" if c.get("detalhes") else "")
        partes = [_indentar(_lista_entidades(c["partes"]), "   ")] if c["partes"] else []
        saida.append("\n".join([cab] + partes))
    return "Camadas, da primeira à última:\n\n" + "\n".join(saida)


def _p_sequencia(dd, ctx):
    nome = {p["id"]: p["rotulo"] for p in dd["participantes"]}
    msgs = []
    for i, m in enumerate(dd["mensagens"], 1):
        linha = f"{i}. {_t(nome[m['de']])} → {_t(nome[m['para']])}: {_t(m['rotulo'])}"
        if m.get("natureza"):
            linha += f" ({m['natureza']})"
        linha += _proc(m) + (f" — {_t(m['detalhes'])}" if m.get("detalhes") else "")
        msgs.append(linha)
    return "Participantes:\n" + _lista_entidades(dd["participantes"]) + "\n\nMensagens em ordem:\n\n" + "\n".join(msgs)


def _p_causa(dd, ctx):
    nome = {f["id"]: f["rotulo"] for f in dd["fatores"]}
    return ("Fatores:\n" + _lista_entidades(dd["fatores"], lambda f: f["natureza"])
            + "\n\nLigações:\n" + _lista_relacoes(dd["ligacoes"], nome.get, "leva a"))


def _p_espectro(dd, ctx):
    e = dd["eixo"]
    linhas = [f"- **{_t(i['rotulo'])}**: {round(i['posicao'] * 100)}%{_proc(i)}" + (f" — {_t(i['detalhes'])}" if i.get("detalhes") else "")
              for i in dd["itens"]]
    return f"Eixo: {_t(e['rotulo'])} (de {_t(e['baixo'])} a {_t(e['alto'])}); a porcentagem indica o avanço rumo a “{_t(e['alto'])}”.\n\n" \
        + "\n".join(linhas)


def _p_antes_depois(dd, ctx):
    nome = {i["id"]: i["rotulo"] for i in dd["antes"]["itens"] + dd["depois"]["itens"]}
    partes = [f"**{_t(dd['antes']['rotulo'])}**\n\n" + _lista_entidades(dd["antes"]["itens"]),
              f"**{_t(dd['depois']['rotulo'])}**\n\n" + _lista_entidades(dd["depois"]["itens"])]
    if dd["mudancas"]:
        partes.append("**Mudanças**\n\n" + _lista_relacoes(dd["mudancas"], nome.get, "vira"))
    return "\n\n".join(partes)


def _p_arvore(dd, ctx):
    nome = {n["id"]: n["rotulo"] for n in dd["nos"]}
    nos = {n["id"]: n for n in dd["nos"]}
    saidas = {}
    for r in dd["ramos"]:
        saidas.setdefault(r["de"], []).append(r)

    def desc(nid, nivel, via=None):
        n = nos[nid]
        pref = f"{_t(via)} → " if via else ""
        linha = "  " * nivel + f"- {pref}**{_t(n['rotulo'])}** ({'decisão' if n['natureza'] == 'decisao' else 'resultado'})" + _proc(n)
        if n.get("detalhes"):
            linha += f": {_t(n['detalhes'])}"
        return "\n".join([linha] + [desc(r["para"], nivel + 1, r["rotulo"]) for r in saidas.get(nid, [])])
    return desc(dd["raiz"], 0)


def _p_fluxo(dd, ctx):
    nome = {e["id"]: e["rotulo"] for e in dd["etapas"]}
    etapas = []
    for i, e in enumerate(dd["etapas"], 1):
        linha = f"{i}. **{_t(e['rotulo'])}** ({e['natureza']})" + _proc(e) + (f": {_t(e['detalhes'])}" if e.get("detalhes") else "")
        etapas.append(linha)
    return "Etapas:\n\n" + "\n".join(etapas) + "\n\nFluxos de dados:\n" + _lista_relacoes(dd["fluxos"], nome.get)


def _p_codigo_anotado(dd, ctx):
    cab = f"{_cod(dd['arquivo'])}\n\n" if dd.get("arquivo") else ""
    notas = []
    for a in dd["anotacoes"]:
        linhas = f"linha {a['inicio']}" if a["inicio"] == a["fim"] else f"linhas {a['inicio']}–{a['fim']}"
        notas.append(f"- {linhas}: {_t(a['texto'])}{_proc(a)}" + (f" — {_t(a['detalhes'])}" if a.get("detalhes") else ""))
    return cab + _cerca(dd["codigo"], dd.get("linguagem")) + "\n\nAnotações:\n" + "\n".join(notas)


def _p_linha_tempo(dd, ctx):
    return "\n".join(f"- **{_t(e['quando'])}** — {_t(e['rotulo'])}{_proc(e)}" + (f": {_t(e['detalhes'])}" if e.get("detalhes") else "")
                     for e in dd["eventos"])


def _procedencias_series(dd):
    marcadas = [f"{_t(s['rotulo'])}: {NOME_PROC.get(s['procedencia'], s['procedencia'])}" for s in dd["series"] if s.get("procedencia")]
    return ("\n\nProcedência das séries — " + "; ".join(marcadas)) if marcadas else ""


def _p_serie_por_categoria(dd, ctx):
    un = dd.get("unidade")
    cab = ["Categoria"] + [s["rotulo"] + (f" ({un})" if un else "") for s in dd["series"]]
    linhas = [[c] + [_num(s["valores"][i]) for s in dd["series"]] for i, c in enumerate(dd["categorias"])]
    return _tabela(cab, linhas) + _procedencias_series(dd)


def _p_pizza(dd, ctx):
    s = dd["series"][0]
    total = sum(s["valores"])
    un = dd.get("unidade")
    linhas = [[c, _num(v), f"{v / total * 100:.1f}%"] for c, v in zip(dd["categorias"], s["valores"])]
    return _tabela(["Categoria", _t(s["rotulo"]) + (f" ({un})" if un else ""), "Parte do total"], linhas) + _procedencias_series(dd)


def _p_dispersao(dd, ctx):
    linhas = [[p["rotulo"], _num(p["x"]), _num(p["y"]), NOME_PROC.get(p.get("procedencia"), "")] for p in dd["pontos"]]
    return _tabela(["Ponto", dd.get("eixoX") or "x", dd.get("eixoY") or "y", "Procedência"], linhas)


def _p_histograma(dd, ctx):
    nums = [float(v) for v in dd["valores"]]
    lo, hi = min(nums), max(nums)
    un = dd.get("unidade")
    sufixo = f" ({un})" if un else ""
    if lo == hi:
        faixas = [(lo, hi, len(nums))]
    else:
        n = max(1, min(20, dd.get("bins") or math.ceil(math.sqrt(len(nums)))))
        larg = (hi - lo) / n
        cont = [0] * n
        for v in nums:
            cont[min(n - 1, int((v - lo) / larg))] += 1
        faixas = [(lo + i * larg, lo + (i + 1) * larg, cont[i]) for i in range(n)]
    linhas = [[f"{_num(a)} a {_num(z)}" if a != z else _num(a), str(q)] for a, z, q in faixas]
    nota = f"\n\nProcedência: {NOME_PROC.get(dd['procedencia'], dd['procedencia'])}" if dd.get("procedencia") else ""
    return f"{len(nums)} valores{sufixo} em {len(faixas)} faixa(s).\n\n" + _tabela(["Faixa" + sufixo, "Quantidade"], linhas) + nota


CONVERSORES_PADRAO = {
    "anatomia": _p_anatomia, "matriz": _p_matriz, "maquina-estados": _p_maquina, "vista-explodida": _p_explodida,
    "sequencia": _p_sequencia, "causa-efeito": _p_causa, "espectro": _p_espectro, "antes-depois": _p_antes_depois,
    "arvore-decisao": _p_arvore, "fluxo-dados": _p_fluxo, "codigo-anotado": _p_codigo_anotado, "linha-tempo": _p_linha_tempo,
    "barras": _p_serie_por_categoria, "linhas": _p_serie_por_categoria, "area": _p_serie_por_categoria,
    "pizza": _p_pizza, "dispersao": _p_dispersao, "histograma": _p_histograma,
}


def _bloco_visual(b, ctx):
    return CONVERSORES_PADRAO[b["padrao"]](b["dados"], ctx) + "\n\n" + ctx.ver()


def _bloco_norma(b, ctx):
    # só aparece num canvas de Change não resolvido: o conteúdo vem do contrato (kg change canvas <id> --resolvido)
    itens = ", ".join(_cod(i) for i in b.get("itens", [])) or "o contrato da Change"
    return f"_Visão normativa **{_t(b['visao'])}** resolvida a partir de:_ {itens}"


CONVERSORES = {
    "norma": _bloco_norma,
    "markdown": _bloco_markdown, "cabecalho": _bloco_cabecalho, "destaque": _bloco_destaque, "aviso": _bloco_aviso,
    "lista": _bloco_lista, "checklist": _bloco_checklist, "tabela": _bloco_tabela, "codigo": _bloco_codigo,
    "metrica": _bloco_metrica, "cartoes": _bloco_cartoes, "etapas": _bloco_etapas, "comparacao": _bloco_comparacao,
    "abas": _bloco_abas, "sanfona": _bloco_sanfona, "arvore": _bloco_arvore, "grade": _bloco_grade, "grafo": _bloco_grafo,
    "visual": _bloco_visual, "diagrama": _bloco_diagrama,
}


def converter_bloco(b, ctx):
    conv = CONVERSORES.get(b["tipo"])
    if conv is None:  # tipo registrado depois desta conversão: não perde o conteúdo nem quebra a exportação
        return f"_Bloco `{b['id']}` do tipo `{b['tipo']}` sem equivalente em Markdown. {ctx.ver()}_"
    corpo = conv(b, ctx)
    if b.get("titulo") and b["tipo"] not in ("destaque", "cabecalho"):
        corpo = f"**{_t(b['titulo'])}**\n\n{corpo}"
    return corpo


def _juntar(blocos, ctx):
    return "\n\n".join(c for c in (converter_bloco(b, ctx) for b in blocos) if c)


# ------------------------------------------------------------------ documento

_URL_SEGURA = re.compile(r"^https?://[^\s<>()\[\]`\\]+$")


def _url(valor):
    """URL http(s) como autolink; qualquer outra coisa vira texto escapado (nunca HTML)."""
    v = str(valor)
    return f"<{v}>" if _URL_SEGURA.match(v) else _t(v)


def _fonte(f):
    if isinstance(f, str):
        return _url(f) if f.startswith(("http://", "https://")) else _t(f)
    tipo = f.get("tipo")
    linhas = f.get("linhas")
    sufixo = f":{linhas[0]}" + (f"-{linhas[-1]}" if linhas[-1] != linhas[0] else "") if linhas else ""
    if tipo == "codigo":
        return _cod(f"{f.get('repo', '')}:{f.get('caminho', '')}{sufixo}")
    if tipo == "doc":
        return _url(f["url"]) if f.get("url") else _cod(f"{f.get('caminho', '')}{sufixo}")
    return _url(f["url"]) if f.get("url") else _t(f.get("referencia", ""))


def _no_secao(doc, secao):
    from .canvas import nos_citados
    return nos_citados({"blocos": secao.get("blocos", [])}) if secao else nos_citados(doc)


def secoes_do_canvas(doc):
    return [s["id"] for s in doc.get("secoes", [])]


def exportar(doc, secao=None, base=None, grafo=None, agora=None):
    """Markdown do canvas inteiro ou de uma seção (`secao` = id). `base`: URL do visualizador para os links;
    `grafo`: grafo carregado (títulos dos nós e recortes); `agora`: instante para o status dos itens do grafo."""
    validar_base(base)
    escolhida = None
    if secao:
        escolhida = next((s for s in doc.get("secoes", []) if s["id"] == secao), None)
        if escolhida is None:
            existentes = ", ".join(secoes_do_canvas(doc)) or "(o canvas não tem seções)"
            raise ErroKG(f"seção inexistente em {doc['id']}: {secao!r}; seções: {existentes}")
    ctx = Contexto(doc, base, grafo, agora)
    partes = []
    if escolhida is None:
        partes.append(f"# {_t(doc['titulo'])}")
        if doc.get("descricao"):
            partes.append(_sem_html(doc["descricao"]))
        partes.append(f"_Canvas `{doc['id']}`, revisão {doc.get('revisao', '?')}. [Abrir no visualizador]({ctx.link()})_")
        if doc.get("blocos"):
            partes.append(_juntar(doc["blocos"], ctx))
        for s in doc.get("secoes", []):
            partes.append(_secao(s, ctx))
    else:
        partes.append(_secao(escolhida, ctx))
        partes.append(f"_Do canvas **{_t(doc['titulo'])}** (`{doc['id']}`, revisão {doc.get('revisao', '?')}). "
                      f"[Abrir a seção no visualizador]({ctx.link(escolhida['id'])})_")
    fontes = doc.get("fontes") or []
    if fontes:
        partes.append("## Fontes\n\n" + "\n".join(f"- {_fonte(f)}" for f in fontes))
    nos = _no_secao(doc, escolhida)
    if nos:
        partes.append("## Nós do grafo citados\n\n" + "\n".join(f"- {ctx.rotulo_no(n)}" for n in nos))
    return "\n\n".join(p for p in partes if p) + "\n"


def _secao(s, ctx):
    ctx.secao = s["id"]
    partes = [f"## {_t(s['titulo'])}"]
    if s.get("pergunta"):
        partes.append(f"**Pergunta:** {_t(s['pergunta'])}")
    if s.get("lead"):
        partes.append(f"_{_t(s['lead'])}_")
    corpo = _juntar(s.get("blocos", []), ctx)
    if corpo:
        partes.append(corpo)
    ctx.secao = None
    return "\n\n".join(partes)


def tipos_sem_conversor():
    """Tipos de bloco e padrões visuais registrados no validador que esta conversão ainda não cobre."""
    return sorted(set(TIPOS_BLOCO) - set(CONVERSORES)) + sorted("visual:" + p for p in set(PADROES) - set(CONVERSORES_PADRAO))
