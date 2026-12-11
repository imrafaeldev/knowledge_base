"""Catálogo e séries históricas de medições do grafo."""

import math
import re

from . import ErroKG, armazenamento, ciclo, fontes, segredos

SENTIDOS = ("menor-melhor", "maior-melhor")
DATA_ISO = re.compile(r"\d{4}-\d{2}-\d{2}(?:T\d{2}:\d{2}(?::\d{2}(?:\.\d{1,6})?)?(?:Z|[+-]\d{2}:\d{2})?)?", re.ASCII)


def _texto(valor):
    return isinstance(valor, str) and bool(valor.strip())


def erros_catalogo(schema):
    metricas = schema.get("metricas", [])
    if not isinstance(metricas, list):
        return ["schema: 'metricas' deve ser uma lista"]
    erros, vistos = [], set()
    for i, m in enumerate(metricas):
        rot = f"schema: metricas[{i}]"
        if not isinstance(m, dict):
            erros.append(f"{rot} deve ser um objeto")
            continue
        mid = m.get("id")
        if not isinstance(mid, str) or not re.fullmatch(r"[a-z0-9]+(?:-[a-z0-9]+)*", mid):
            erros.append(f"{rot}: id inválido (use kebab-case)")
        elif mid in vistos:
            erros.append(f"{rot}: métrica duplicada: {mid}")
        else:
            vistos.add(mid)
        for campo in ("nome", "unidade"):
            if not _texto(m.get(campo)):
                erros.append(f"{rot}: '{campo}' deve ser um texto não vazio")
        if m.get("sentido") not in SENTIDOS:
            erros.append(f"{rot}: sentido inválido (use {' ou '.join(SENTIDOS)})")
    return erros


def catalogo(schema):
    erros = erros_catalogo(schema)
    if erros:
        raise ErroKG("; ".join(erros))
    return {m["id"]: m for m in schema.get("metricas", [])}


def obter_metrica(metricas, mid):
    if not isinstance(mid, str) or mid not in metricas:
        raise ErroKG(f"métrica desconhecida: {mid!r}. Válidas: {', '.join(sorted(metricas)) or 'nenhuma'}; use 'kg metricas adicionar'")
    return metricas[mid]


def _data(valor):
    if not isinstance(valor, str) or not DATA_ISO.fullmatch(valor):
        raise ErroKG(f"data ISO inválida: {valor!r}")
    return ciclo.parse_data(valor)


def _numero(valor):
    try:
        return type(valor) in (int, float) and math.isfinite(valor)
    except OverflowError:
        return False


def _condicoes(valor):
    if not isinstance(valor, dict) or not all(_texto(k) and isinstance(v, str) for k, v in valor.items()):
        raise ErroKG("'condicoes' deve ser um objeto de pares chave-valor de texto")
    return valor


def _validar_fonte(fonte, gravada=False):
    tipo = fonte.get("tipo") if isinstance(fonte, dict) else None
    if tipo not in fontes.TIPOS:
        raise ErroKG("fonte com tipo inválido (use codigo, doc, pesquisa ou conversa)")
    obrigatorios = {
        "codigo": _texto(fonte.get("repo")) and _texto(fonte.get("caminho")),
        "doc": _texto(fonte.get("caminho")) or _texto(fonte.get("url")),
        "pesquisa": _texto(fonte.get("url")) or _texto(fonte.get("referencia")),
        "conversa": _texto(fonte.get("referencia")),
    }
    if not obrigatorios[tipo]:
        raise ErroKG(f"fonte '{tipo}' incompleta")
    if any(k in fonte and not isinstance(fonte[k], str) for k in ("repo", "caminho", "url", "referencia")):
        raise ErroKG("repo, caminho, url e referencia da fonte devem ser textos")
    if "linhas" in fonte:
        try:
            fontes.parse_linhas(fonte["linhas"])
        except (IndexError, TypeError, ValueError, OverflowError):
            raise ErroKG("linhas inválidas na fonte") from None
    if gravada and fontes.eh_local(fonte) and not _texto(fonte.get("hash")):
        raise ErroKG("fonte local sem hash")


def _validar(m, metricas, alvos, gravada=False):
    if not isinstance(m, dict):
        raise ErroKG("medição deve ser um objeto")
    metrica = obter_metrica(metricas, m.get("metrica"))
    if not isinstance(m.get("alvo"), str) or m["alvo"] not in alvos:
        raise ErroKG(f"alvo de medição inexistente: {m.get('alvo')!r}")
    if m.get("unidade") != metrica["unidade"]:
        raise ErroKG(f"unidade de {metrica['id']} deve ser {metrica['unidade']!r}")
    if not _numero(m.get("valor")):
        raise ErroKG("'valor' deve ser um número finito")
    _data(m.get("em"))
    if not _texto(m.get("ambiente")) or len(m["ambiente"]) > 120:
        raise ErroKG("'ambiente' deve ser um texto de 1 a 120 caracteres")
    _condicoes(m.get("condicoes", {}))
    if "nota" in m and not isinstance(m["nota"], str):
        raise ErroKG("'nota' deve ser um texto")
    _validar_fonte(m.get("fonte"), gravada)


def _chave(m):
    return m["metrica"], m["alvo"], _data(m["em"]), m["ambiente"], tuple(sorted(m.get("condicoes", {}).items()))


def erros_grafo(grafo, schema):
    erros = erros_catalogo(schema)
    if erros:
        return erros
    metricas = catalogo(schema)
    alvos = {n.get("id") for n in grafo.get("nos", [])}
    for no in grafo.get("nos", []):
        medidas = no.get("medicoes", [])
        rot = f"nó {no.get('id')}: medicoes"
        if not isinstance(medidas, list):
            erros.append(f"{rot} deve ser uma lista")
            continue
        vistos = set()
        for i, m in enumerate(medidas):
            try:
                _validar(m, metricas, alvos, gravada=True)
                chave = _chave(m)
                if chave in vistos:
                    raise ErroKG("medição duplicada")
                vistos.add(chave)
            except ErroKG as e:
                erros.append(f"{rot}[{i}]: {e}")
    return erros


def _ponto(m, no, metrica):
    """Cópia da medição com o nó portador e a fonte no lugar de consulta."""
    saida = {k: v for k, v in m.items() if k != "metrica"}
    saida.update(metrica=m["metrica"], no=no["id"], fonte=m.get("fonte"))
    return saida


def _varios(p, campo):
    valor = p.get(campo)
    if valor is None or valor == []:
        return None
    return {valor} if isinstance(valor, str) else set(valor)


def consultar(grafo, schema, p):
    """Séries por alvo: pontos ordenados por data, último valor, variação e melhor valor (spec "Consulta de séries").

    Filtra por métrica (obrigatória), `alvos`, `tarefa`, `ambiente`, `condicoes`, `desde`/`ate`; medições de nós
    obsoletos ficam de fora salvo `incluir_obsoletos`.
    """
    metricas = catalogo(schema)
    metrica = obter_metrica(metricas, p.get("metrica"))
    alvos = _varios(p, "alvos")
    ambiente = _varios(p, "ambiente")
    condicoes = p.get("condicoes") or {}
    desde = _data(p["desde"]) if p.get("desde") else None
    ate = _data(p["ate"]) if p.get("ate") else None
    tag_tarefa = _tag(p.get("tarefa"))
    series = {}
    for no in grafo.get("nos", []):
        if no.get("ciclo", {}).get("status") == "obsoleto" and not p.get("incluir_obsoletos"):
            continue
        if tag_tarefa and tag_tarefa not in (no.get("tags") or []):
            continue
        for m in no.get("medicoes", []):
            if m["metrica"] != metrica["id"]:
                continue
            if alvos and m["alvo"] not in alvos:
                continue
            if ambiente and m["ambiente"] not in ambiente:
                continue
            if any(m.get("condicoes", {}).get(k) != v for k, v in condicoes.items()):
                continue
            em = _data(m["em"])
            if desde and em < desde or ate and em > ate:
                continue
            alvo = series.setdefault(m["alvo"], {"alvo": m["alvo"], "unidade": metrica["unidade"], "pontos": []})
            alvo["pontos"].append(_ponto(m, no, metrica))
    menor = metrica["sentido"] == "menor-melhor"
    for alvo in series.values():
        alvo["pontos"].sort(key=lambda x: _data(x["em"]))
        valores = [x["valor"] for x in alvo["pontos"]]
        alvo["ultimo"] = valores[-1]
        alvo["melhor"] = min(valores) if menor else max(valores)
        if len(valores) >= 2:
            anterior, ultimo = valores[-2], valores[-1]
            alvo["variacao"] = ultimo - anterior
            alvo["variacaoPercentual"] = (ultimo - anterior) / anterior if anterior else None
        else:
            alvo["variacao"] = alvo["variacaoPercentual"] = None
    return {"metrica": metrica, "series": [series[a] for a in sorted(series)]}


def _tag(tarefa):
    from .modelo import tag_tarefa

    return tag_tarefa(tarefa)


def registrar(raiz, dados, por, sessao):
    """Registra ou corrige um ponto na trava do grafo, sem tocar no ciclo."""
    nid = dados.get("no")
    metrica = obter_metrica(catalogo(armazenamento.carregar_schema(raiz)), dados.get("metrica"))
    m = {k: dados[k] for k in ("metrica", "valor", "em", "ambiente", "condicoes", "nota", "fonte") if k in dados}
    m.update(alvo=dados.get("alvo", nid), unidade=dados.get("unidade", metrica["unidade"]))
    segredos.exigir_sem_segredos(m, "medição")
    if isinstance(m.get("fonte"), str):
        m["fonte"] = fontes.parse_fonte_texto(m["fonte"])
    with armazenamento.transacao(raiz, ciclo.agora_iso(), diario={"operacao": "atualizar", "alvo": nid, "por": por,
                                                                "sessao": sessao}) as grafo:
        nos = {n["id"]: n for n in grafo["nos"]}
        if not isinstance(nid, str) or nid not in nos:
            raise ErroKG(f"nó portador não encontrado: {nid!r}")
        _validar(m, {metrica["id"]: metrica}, nos)
        segredos.exigir_sem_segredos(m["fonte"], "fonte da medição")
        m["fonte"] = fontes.normalizar(raiz, m["fonte"])
        medidas = nos[nid].setdefault("medicoes", [])
        chave = _chave(m)
        for i, anterior in enumerate(medidas):
            if _chave(anterior) == chave:
                medidas[i] = m
                break
        else:
            medidas.append(m)
    return {"no": nid, "medicao": m}


def _dia(em):
    return str(em)[:10]


def _fmt(v):
    """Formata um filtro do motivo no mesmo formato do leitor (paridade Python × JS)."""
    if isinstance(v, dict):
        return "|".join(f"{k}:{x}" for k, x in sorted(v.items()))
    if isinstance(v, (list, tuple)):
        return ",".join(str(x) for x in v)
    return str(v)


def _descrever(consulta):
    filtros = ", ".join(f"{k}={_fmt(v)}" for k, v in consulta.items() if k != "metrica" and v)
    return f"métrica {consulta.get('metrica')}" + (f" com {filtros}" if filtros else "")


def resolver(grafo, schema, consulta):
    """Resolve a consulta de um bloco `visual` (spec "Gráfico alimentado por medições") no formato do gráfico.

    `agrupar: "alvo"` faz uma categoria por alvo com o último valor; `"data"` (padrão) faz uma série por alvo ao
    longo dos dias, com `null` no dia sem medição. Cada série carrega `pontos` (com fonte e nó portador) para o
    detalhe do leitor. Sem pontos, devolve `{vazio: true, motivo}` explicando a consulta. Paridade com o leitor em
    `knowledge/viewer/medicoes.js`, verificada por `tests/fixtures/kg_medicoes.json`.
    """
    r = consultar(grafo, schema, consulta)
    metrica = r["metrica"]
    base = {"metrica": {k: metrica[k] for k in ("id", "nome", "unidade", "sentido")}}
    if not r["series"]:
        return {**base, "vazio": True, "motivo": f"a consulta ({_descrever(consulta)}) não devolveu medições"}
    agrupar = consulta.get("agrupar") or "data"
    if agrupar == "alvo":
        ultimos = [s["pontos"][-1] for s in r["series"]]
        return {**base, "agrupar": "alvo", "categorias": [s["alvo"] for s in r["series"]],
                "series": [{"id": "ultimo", "rotulo": "último valor", "procedencia": "verificado",
                            "valores": [u["valor"] for u in ultimos], "pontos": ultimos}]}
    # data: uma série por alvo ao longo dos dias; duas medições no mesmo dia viram a última do dia
    por_alvo = []
    for s in r["series"]:
        dias = {}
        for p in s["pontos"]:
            dias[_dia(p["em"])] = p
        por_alvo.append((s["alvo"], dias))
    categorias = sorted({d for _, dias in por_alvo for d in dias})
    from .modelo import slugificar

    series = []
    for alvo, dias in por_alvo:
        series.append({"id": slugificar(alvo), "rotulo": alvo, "procedencia": "verificado",
                       "valores": [dias[d]["valor"] if d in dias else None for d in categorias],
                       "pontos": [dias[d] for d in categorias if d in dias]})
    return {**base, "agrupar": "data", "categorias": categorias, "series": series}
