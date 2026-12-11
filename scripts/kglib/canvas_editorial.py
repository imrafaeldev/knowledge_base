"""Inspeção editorial do canvas (spec conhecimento-canvas/documento, "Inspeção editorial").

Avisos com `nivel: "editorial"` que não bloqueiam a gravação (só `estrito` os transforma em erro): `verificado` sem
sustentação, datas relativas (sem "hoje", que é "atualmente"; código fica fora), termos de leitura ausentes do texto, seção sem âncora, métrica sem unidade ou contexto e
link interno quebrado. Registra-se no validador do núcleo ao ser importado.
"""

import re
from urllib.parse import parse_qs

from . import canvas_dsl as d
from .canvas_dsl import NIVEL_EDITORIAL, em

LIMITE_VERIFICADO = 10  # avisos de `verificado` por documento; o excedente vira um resumo

# datas relativas (PT e EN), comparadas sobre o texto normalizado (minúsculas, sem acento)
DATAS_RELATIVAS = (
    "anteontem", "ontem", "amanha", "semana passada", "semana retrasada", "proxima semana", "semana que vem",
    "esta semana", "essa semana", "mes passado", "proximo mes", "mes que vem", "este mes", "neste mes", "ano passado",
    "ano que vem", "recentemente", "ultimamente", "ha pouco", "ha pouco tempo",
    "yesterday", "tomorrow", "last week", "next week", "this week", "last month", "next month", "this month",
    "last year", "next year", "recently", "lately",
)
RELATIVA = re.compile(r"(?<![\w])(" + "|".join(sorted((re.escape(x) for x in DATAS_RELATIVAS), key=len, reverse=True))
                      + r")(?![\w])")
# chaves que não são texto legível (identificadores, enums, referências, código)
CHAVES_ESTRUTURAIS = frozenset((
    "id", "tipo", "no", "nos", "variante", "composicao", "densidade", "importancia", "padrao", "natureza", "procedencia",
    "linguagem", "hash", "commit", "codigo", "arquivo", "tema", "op", "de", "para", "pai", "raiz", "bloco", "aresta",
    "passo", "canvas", "pagina", "indice", "tendencia", "direcao", "distribuicao", "enfase", "estado", "papel"))
CHAVES_FORA = frozenset(("fontes", "documentacao", "tags", "semantica", "nos"))
FONTE_EM_TEXTO = re.compile(r"\b(?:codigo|doc|pesquisa|conversa):\S+")
LINK_MD = re.compile(r"\]\(\s*([^)\s]+)")
CODIGO_CERCADO = re.compile(r"```.*?(?:```|\Z)|~~~.*?(?:~~~|\Z)", re.DOTALL)
CODIGO_INLINE = re.compile(r"`[^`\n]*`")
NUMERO_PURO = re.compile(r"^[+\-]?\s*[\d.,\s]+$")


def _textos(valor, caminho="", chave=""):
    """(caminho, texto) de cada texto legível do documento, sem metadados, código nem fontes."""
    if isinstance(valor, str):
        if chave not in CHAVES_ESTRUTURAIS:
            yield caminho, valor
    elif isinstance(valor, list):
        for i, x in enumerate(valor):
            yield from _textos(x, em(caminho, i), chave)
    elif isinstance(valor, dict):
        for k, x in valor.items():
            if k in d.CAMPOS_SISTEMA or (not caminho and k in CHAVES_FORA):
                continue
            yield from _textos(x, em(caminho, k), k)


def _itens(valor, caminho=""):
    """(caminho, dict) de todo objeto do documento, em ordem."""
    if isinstance(valor, dict):
        yield caminho, valor
        for k, x in valor.items():
            if k in d.CAMPOS_SISTEMA or (not caminho and k in CHAVES_FORA):
                continue
            yield from _itens(x, em(caminho, k))
    elif isinstance(valor, list):
        for i, x in enumerate(valor):
            yield from _itens(x, em(caminho, i))


def _nos_citados(doc, ctx):
    """Nós do grafo citados pelo canvas (topo, blocos `grafo`, `no` de cartões/diagramas); o roteiro fica de fora, pois
    seus `no` são ids de nós de diagrama."""
    citados = set(doc.get("nos", []) or [])
    for _, o in _itens({k: v for k, v in doc.items() if k not in ("nos", "roteiro")}):
        achados = [o["no"]] if isinstance(o.get("no"), str) else []
        if o.get("tipo") == "grafo":
            achados += [x for x in o.get("nos", []) if isinstance(x, str)]
        citados.update(x for x in achados if d.ID_NO.match(x) and (ctx.nos_existentes is None or x in ctx.nos_existentes))
    return citados


def _editorial(ctx, caminho, codigo, mensagem, dica):
    ctx.aviso(caminho, mensagem, dica, NIVEL_EDITORIAL, codigo)


def _verificado(doc, ctx):
    if doc.get("fontes") or _nos_citados(doc, ctx):
        return
    sem = [c for c, o in _itens(doc) if o.get("procedencia") == "verificado"]
    for c in sem[:LIMITE_VERIFICADO]:
        _editorial(ctx, c, "EDITORIAL_VERIFICADO_SEM_SUSTENTACAO",
                   "procedência 'verificado' sem fonte nem nó citado no canvas",
                   "Acrescente a fonte em 'fontes' ou o nó em 'nos' que sustenta o item, ou use 'inferido' ou 'hipotetico'")
    if len(sem) > LIMITE_VERIFICADO:
        _editorial(ctx, sem[LIMITE_VERIFICADO], "EDITORIAL_VERIFICADO_SEM_SUSTENTACAO",
                   f"mais {len(sem) - LIMITE_VERIFICADO} itens 'verificado' sem fonte nem nó citado (avisos omitidos)",
                   "Acrescente fontes ou nós ao canvas, ou troque a procedência")


def _datas_relativas(doc, ctx):
    for caminho, t in _textos(doc):
        sem_codigo = CODIGO_INLINE.sub(" ", CODIGO_CERCADO.sub(" ", t))  # código não é prosa datada
        achadas = list(dict.fromkeys(m.group(1) for m in RELATIVA.finditer(d._normal(sem_codigo))))
        if achadas:
            _editorial(ctx, caminho, "EDITORIAL_DATA_RELATIVA",
                       "data relativa no texto: " + ", ".join(repr(a) for a in achadas),
                       "Documentos duram mais que o dia em que foram escritos: use a data (AAAA-MM-DD) ou o marco (versão, commit)")


def _termo_presente(termo, texto):
    achado = texto.find(termo)
    while achado >= 0:
        fim = achado + len(termo)
        if (achado == 0 or not _palavra(texto[achado - 1])) and (fim >= len(texto) or not _palavra(texto[fim])):
            return True
        achado = texto.find(termo, achado + 1)
    return False


def _palavra(c):
    return c.isalnum() or c == "_"


def _termos(doc, ctx):
    termos = (doc.get("semantica") or {}).get("termos") or []
    if not termos:
        return
    corpo = d._normal(" ".join(t for _, t in _textos({k: v for k, v in doc.items() if k != "semantica"})))
    for i, t in enumerate(termos):
        if not _termo_presente(d._normal(t["texto"]), corpo):
            _editorial(ctx, em(em(em("semantica", "termos"), i), "texto"), "EDITORIAL_TERMO_AUSENTE",
                       f"termo de leitura ausente do texto: {t['texto']!r}",
                       "Use a expressão como aparece no texto do documento (o destaque é literal) ou remova o termo")


def _caminho_fonte(f):
    """Caminho (ou referência) de uma fonte do topo, sem tipo, repo nem intervalo de linhas."""
    if isinstance(f, dict):
        return str(f.get("caminho") or f.get("url") or f.get("referencia") or "")
    partes = str(f).split(":")
    if partes[0] == "codigo" and len(partes) > 2:
        partes = partes[2:]
    elif partes[0] in ("doc", "pesquisa", "conversa", "codigo"):
        partes = partes[1:]
    if len(partes) > 1 and re.fullmatch(r"\d+(-\d+)?", partes[-1]):
        partes = partes[:-1]
    return ":".join(partes)


def _mencoes_do_topo(doc, ctx):
    """Textos que, citados numa seção, a ancoram: nome e caminho das fontes do topo; id, slug e título dos nós do topo."""
    fontes = set()
    for f in doc.get("fontes", []) or []:
        c = _caminho_fonte(f).strip().lower()
        for t in (c, c.rsplit("/", 1)[-1]):
            if len(t) >= 3:
                fontes.add(t)
    nos = set()
    for nid in doc.get("nos", []) or []:
        for t in (nid, nid.split(":", 1)[-1], (ctx.titulos_nos or {}).get(nid, "")):
            t = d._normal(t)
            if len(t) >= 3:
                nos.add(t)
    # nome do arquivo sem extensão ("proposal" de proposal.md): seções costumam levar o nome da fonte no título
    radicais = {d._normal(f.rsplit("/", 1)[-1].rsplit(".", 1)[0]) for f in fontes if "." in f.rsplit("/", 1)[-1]}
    return fontes, nos, {r for r in radicais if len(r) >= 4}


def _ancorada(secao, mencoes):
    for _, o in _itens(secao):
        if o.get("tipo") in ("grafo",) or isinstance(o.get("no"), str):
            return True
        if o.get("tipo") == "codigo" and o.get("arquivo"):
            return True
        if o.get("padrao") == "codigo-anotado":
            return True
    textos = [t for _, t in _textos(secao)]
    if any(FONTE_EM_TEXTO.search(t) or "#sel=" in t for t in textos):
        return True
    fontes, nos, radicais = mencoes
    bruto = " ".join(textos).lower()
    if any(f in bruto for f in fontes):
        return True
    normal = d._normal(bruto)
    return any(_termo_presente(n, normal) for n in nos | radicais | {r + "s" for r in radicais})


def _secoes(doc, ctx):
    secoes = doc.get("secoes") or []
    if len(secoes) < 2:
        return
    mencoes = _mencoes_do_topo(doc, ctx)
    for i, s in enumerate(secoes):
        if not _ancorada(s, mencoes):
            _editorial(ctx, em("secoes", i), "EDITORIAL_SECAO_SEM_ANCORA",
                       f"seção {s['id']!r} sem nó, fonte nem recorte do grafo",
                       "Inclua um bloco 'grafo' ou um cartão/diagrama com 'no', um trecho de código com 'arquivo' ou cite no texto "
                       "uma fonte (nome do arquivo) ou um nó do canvas")


def _metricas(doc, ctx):
    for c, o in _itens(doc):
        if o.get("tipo") != "metrica" or o.get("contexto"):
            continue
        v = o.get("valor")
        if isinstance(v, (int, float)) or (isinstance(v, str) and NUMERO_PURO.match(v)):
            _editorial(ctx, c, "EDITORIAL_METRICA_SEM_UNIDADE", f"métrica {o.get('rotulo', '')!r} sem unidade no valor nem contexto",
                       "Escreva a unidade no valor (ex.: '312 s', '97%') ou explique em 'contexto' o que foi medido")


def _links(doc, ctx):
    if ctx.canvases is None and ctx.nos_existentes is None:
        return
    proprias = {s["id"] for s in doc.get("secoes", []) or []}
    for caminho, t in _textos(doc):
        for m in LINK_MD.finditer(t):
            href = m.group(1)
            if "#" not in href or not (href.startswith("#") or href.startswith("index.html#")):
                continue
            q = parse_qs(href.split("#", 1)[1])
            alvo, secao, no = (q.get(k, [None])[0] for k in ("c", "secao", "sel"))
            if no and ctx.nos_existentes is not None and no not in ctx.nos_existentes:
                _editorial(ctx, caminho, "EDITORIAL_LINK_INEXISTENTE", f"link para nó inexistente: {no}",
                           "Corrija o id do nó (kg buscar) ou remova o link")
            if alvo and ctx.canvases is not None and alvo != ctx.canvas_id and alvo not in ctx.canvases:
                _editorial(ctx, caminho, "EDITORIAL_LINK_INEXISTENTE", f"link para canvas inexistente: {alvo}",
                           "Confira o id com 'kg canvas listar' ou remova o link")
                continue
            if secao:
                if not alvo or alvo == ctx.canvas_id:
                    existentes = proprias
                elif ctx.canvases is not None:
                    existentes = ctx.canvases.get(alvo, set())
                else:
                    continue
                if secao not in existentes:
                    _editorial(ctx, caminho, "EDITORIAL_LINK_INEXISTENTE",
                               f"link para seção inexistente: {secao}" + (f" (canvas {alvo})" if alvo else ""),
                               f"Seções disponíveis: {', '.join(sorted(existentes)) or '(nenhuma)'}")


def verificar(doc, ctx):
    _verificado(doc, ctx)
    _datas_relativas(doc, ctx)
    _termos(doc, ctx)
    _secoes(doc, ctx)
    _metricas(doc, ctx)
    _links(doc, ctx)


d.VERIFICACOES.append(verificar)
