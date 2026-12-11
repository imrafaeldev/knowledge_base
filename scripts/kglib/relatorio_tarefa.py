"""Dados consolidados e relatório Markdown de uma tarefa."""

from collections import Counter
from copy import deepcopy
from urllib.parse import quote

from . import ErroKG, ciclo, modelo, tarefas

GRUPOS = {
    "decisoes": {"decisao"},
    "regrasEFluxos": {"regra-negocio", "fluxo", "runbook"},
}
ROTULOS = {"decisoes": "Decisões", "regrasEFluxos": "Regras e fluxos", "conhecimento": "Conhecimento"}
LIMITE_MARKDOWN = 30


def specs_do_dir(dados):
    """{capacidade: spec vigente} de data/<projeto>/specs; vazio sem specs ou com arquivo ilegível (a página da tarefa
    mostra o resto; `kg spec listar` aponta o arquivo corrompido)."""
    from . import arquivos
    from .normas import ErroNorma, repo

    if not (dados / "specs").is_dir():
        return {}
    try:
        with arquivos.leitura(dados):
            return repo.ler_specs(dados)
    except (ErroNorma, OSError):
        return {}


def _datas(item):
    c = item.get("ciclo") or {}
    saida = [c.get("criadoEm"), c.get("validadoEm")]
    saida.extend(h.get("em") for h in c.get("historico", []))
    saida.extend(item.get(k) for k in ("criadoEm", "atualizadoEm"))
    return [d for d in saida if isinstance(d, str) and d]


def _autores(item):
    c = item.get("ciclo") or {}
    origem = modelo.origem_de(item) or {}
    saida = {item.get(k) for k in ("criadoPor", "atualizadoPor")} | {origem.get("criadoPor")}
    saida.update(h.get("por") for h in c.get("historico", []))
    saida.update(h.get("por") for h in item.get("historico", []))
    return {a for a in saida if isinstance(a, str) and a}


def _resumo(item, natureza, status):
    resultado = {"id": item["id"], "natureza": natureza, "titulo": item.get("titulo", ""),
                 "status": status, "fontes": item.get("fontes", [])}
    if natureza == "no":
        resultado.update(tipo=item.get("tipo"), resumo=item.get("resumo", ""))
    elif natureza == "aresta":
        resultado.update(tipo=item.get("tipo"), origem=item.get("origem"), destino=item.get("destino"),
                         descricao=item.get("descricao", ""), proximidade=item.get("proximidade"))
    else:
        resultado.update(revisao=item.get("revisao"), estado=item.get("estado", "atual"))
    return resultado


def _specs_da_tarefa(specs, vinculadas, ids_nos):
    """Specs da tarefa: as vinculadas no registro e as vigentes cujos requisitos citam nós da tarefa (`viaNos`).
    Uma spec vinculada que deixou de existir aparece com `existe: false` (o agente revalida ou desvincula)."""
    saida = {}
    for cap in vinculadas:
        s = (specs or {}).get(cap)
        saida[cap] = {"capacidade": cap, "vinculada": True, "existe": s is not None,
                      "proposito": (s or {}).get("proposito", ""), "revisao": (s or {}).get("revisao"),
                      "requisitos": len((s or {}).get("requisitos") or []), "citam": []}
    for cap, s in sorted((specs or {}).items()):
        if not s:
            continue
        citam = [{"requisito": r["id"], "nome": r.get("nome", r["id"]),
                  "nos": sorted(set(r.get("nos") or []) & ids_nos)}
                 for r in s.get("requisitos") or [] if set(r.get("nos") or []) & ids_nos]
        if not citam and cap not in saida:
            continue
        item = saida.setdefault(cap, {"capacidade": cap, "vinculada": False, "existe": True,
                                      "proposito": s.get("proposito", ""), "revisao": s.get("revisao"),
                                      "requisitos": len(s.get("requisitos") or []), "citam": []})
        item["citam"] = citam
    itens = list(saida.values())
    itens.sort(key=lambda i: (not i["vinculada"], i["capacidade"]))
    return itens


def montar(grafo, canvases, tarefa, agora=None, specs=None):
    """Monta a mesma visão usada pela API, CLI e visualizador; nunca grava. `specs`: {capacidade: spec vigente}."""
    tid, tag = tarefas.id_tarefa(tarefa)
    todos_nos = [n for n in grafo.get("nos", []) if tag in (n.get("tags") or []) and not tarefas.extraido(n)]
    docs = [c for c in canvases or [] if tag in (c.get("tags") or [])]
    registro = tarefas.registro(grafo).get(tid)
    if not todos_nos and not docs and registro is None:
        existentes = sorted({t[len(tarefas.PREFIXO):] for n in grafo.get("nos", [])
                             for t in tarefas.tags_de_tarefa(n.get("tags"))})
        existentes += sorted({t[len(tarefas.PREFIXO):] for c in canvases or []
                              for t in tarefas.tags_de_tarefa(c.get("tags")) if t[len(tarefas.PREFIXO):] not in existentes})
        raise tarefas._erro("TAREFA_DESCONHECIDA",
                            f"nenhum nó, canvas ou registro da tarefa {tid}", "tarefa",
                            f"Tarefas existentes: {', '.join(existentes) or 'nenhuma'}")

    agora = agora or ciclo.agora_dt()
    obsoletos, ativos = [], []
    for n in todos_nos:
        status = ciclo.status_efetivo(n, agora)
        item = _resumo(n, "no", status)
        if status == "obsoleto":
            obsoletos.append(item)
        else:
            ativos.append(item)
    grupos = {k: [] for k in (*GRUPOS, "conhecimento")}
    for item in ativos:
        grupo = next((nome for nome, tipos in GRUPOS.items() if item["tipo"] in tipos), "conhecimento")
        grupos[grupo].append(item)
    for itens in grupos.values():
        itens.sort(key=lambda i: (i["tipo"], i["titulo"].casefold(), i["id"]))

    ids = {n["id"] for n in ativos}
    arestas = [_resumo(a, "aresta", ciclo.status_efetivo(a, agora))
               for a in grafo.get("arestas", [])
               if a.get("origem") in ids and a.get("destino") in ids]
    arestas.sort(key=lambda a: a["id"])
    canvas_saida = [_resumo(c, "canvas", c.get("estado", "atual")) for c in docs]
    canvas_saida.sort(key=lambda c: c["id"])
    pendentes = [i for i in ativos if i["status"] in ("vencido", "suspeito")]
    specs_saida = _specs_da_tarefa(specs, (registro or {}).get("specs") or [], ids)
    itens_data = [*todos_nos, *docs]
    datas = [d for item in itens_data for d in _datas(item)]
    autores = sorted({a for item in itens_data for a in _autores(item)})
    return {
        "tarefa": tid, "tag": tag,
        "periodo": {"desde": min(datas) if datas else None, "ate": max(datas) if datas else None},
        "autores": autores,
        "contagens": {"nos": len(todos_nos) - len(obsoletos), "obsoletos": len(obsoletos),
                      "arestas": len(arestas), "canvases": len(canvas_saida), "specs": len(specs_saida),
                      "pendentes": len(pendentes),
                      "porTipo": dict(sorted(Counter(i["tipo"] for i in ativos).items()))},
        **grupos, "canvases": canvas_saida, "specs": specs_saida, "pendentes": pendentes, "obsoletos": obsoletos,
        "recorte": {"nos": ativos, "arestas": arestas},
        "registro": registro,
    }


def _destaque(d):
    """Título que resume a tarefa no índice: a primeira síntese, senão a primeira decisão, senão o nó mais recente."""
    sinteses = set((d.get("registro") or {}).get("sinteses") or [])
    nos = [*d.get("decisoes", []), *d.get("regrasEFluxos", []), *d.get("conhecimento", [])]
    for i in nos:
        if i["id"] in sinteses:
            return i["titulo"]
    if d.get("decisoes"):
        return d["decisoes"][0]["titulo"]
    if nos:
        return nos[0]["titulo"]
    return (d.get("canvases") or [{}])[0].get("titulo") or ""


def _linha_indice(tid, d):
    return {"tarefa": tid, "periodo": d["periodo"], "autores": d["autores"], "contagens": d["contagens"],
            "estado": (d.get("registro") or {}).get("estado"), "destaque": _destaque(d)}


def listar(grafo, canvases, specs=None):
    """Índice de tarefas ordenado pela última atividade."""
    ids = set(tarefas.registro(grafo))
    for item in [*grafo.get("nos", []), *(canvases or [])]:
        ids.update(t[len(tarefas.PREFIXO):] for t in tarefas.tags_de_tarefa(item.get("tags")))
    saida = []
    for tid in sorted(ids):
        try:
            d = montar(grafo, canvases, tid, specs=specs)
        except ErroKG:
            continue
        saida.append(_linha_indice(tid, d))
    saida.sort(key=lambda d: (d["periodo"]["ate"] or "", d["tarefa"]), reverse=True)
    return saida


def _ids(grafo, canvases):
    ids = set(tarefas.registro(grafo))
    for item in [*grafo.get("nos", []), *(canvases or [])]:
        ids.update(t[len(tarefas.PREFIXO):] for t in tarefas.tags_de_tarefa(item.get("tags")))
    return ids


def _com_projeto(dados, projeto):
    """Marca os itens para que uma página agregada possa voltar ao grafo certo."""
    dados = deepcopy(dados)
    dados["projeto"] = projeto
    dados["projetos"] = [projeto]
    for grupo in ("decisoes", "regrasEFluxos", "conhecimento", "canvases", "specs", "pendentes", "obsoletos"):
        for item in dados.get(grupo, []):
            item["projeto"] = projeto
    for item in dados.get("recorte", {}).get("nos", []):
        item["projeto"] = projeto
    for item in dados.get("recorte", {}).get("arestas", []):
        item["projeto"] = projeto
    return dados


def combinar(dados):
    """Combina relatórios da mesma tarefa vindos de projetos diferentes."""
    dados = list(dados)
    if not dados:
        return None
    primeiro = dados[0]
    grupos = {grupo: [item for d in dados for item in d.get(grupo, [])]
              for grupo in ("decisoes", "regrasEFluxos", "conhecimento")}
    for itens in grupos.values():
        itens.sort(key=lambda i: (i.get("tipo", ""), i.get("titulo", "").casefold(), i["id"], i.get("projeto", "")))
    canvases = [item for d in dados for item in d.get("canvases", [])]
    canvases.sort(key=lambda i: (i["id"], i.get("projeto", "")))
    specs = [item for d in dados for item in d.get("specs", [])]
    specs.sort(key=lambda i: (not i.get("vinculada"), i["capacidade"], i.get("projeto", "")))
    pendentes = [item for d in dados for item in d.get("pendentes", [])]
    obsoletos = [item for d in dados for item in d.get("obsoletos", [])]
    nos = [item for d in dados for item in d.get("recorte", {}).get("nos", [])]
    arestas = [item for d in dados for item in d.get("recorte", {}).get("arestas", [])]
    por_tipo = Counter()
    for d in dados:
        por_tipo.update(d.get("contagens", {}).get("porTipo", {}))
    registros = [d["registro"] for d in dados if d.get("registro")]
    registro = None
    if len(registros) == 1:
        registro = registros[0]
    elif registros:
        registro = {
            "estado": "encerrada" if all(r.get("estado") == "encerrada" for r in registros) else "aberta",
            "sinteses": sorted({s for r in registros for s in r.get("sinteses", [])}),
            "specs": sorted({s for r in registros for s in r.get("specs", [])}),
        }
    projetos = sorted({d.get("projeto") for d in dados if d.get("projeto")})
    return {
        "tarefa": primeiro["tarefa"], "tag": primeiro["tag"],
        "periodo": {"desde": min((d["periodo"]["desde"] for d in dados if d["periodo"]["desde"]), default=None),
                    "ate": max((d["periodo"]["ate"] for d in dados if d["periodo"]["ate"]), default=None)},
        "autores": sorted({a for d in dados for a in d.get("autores", [])}),
        "contagens": {
            "nos": sum(d["contagens"]["nos"] for d in dados),
            "obsoletos": sum(d["contagens"]["obsoletos"] for d in dados),
            "arestas": sum(d["contagens"]["arestas"] for d in dados),
            "canvases": sum(d["contagens"]["canvases"] for d in dados),
            "specs": len(specs), "pendentes": len(pendentes),
            "porTipo": dict(sorted(por_tipo.items())),
        },
        **grupos, "canvases": canvases, "specs": specs, "pendentes": pendentes, "obsoletos": obsoletos,
        "recorte": {"nos": nos, "arestas": arestas}, "registro": registro,
        "projeto": projetos[0] if len(projetos) == 1 else None,
        "projetos": projetos,
    }


def montar_multiplos(projetos, tarefa, agora=None):
    """Monta uma tarefa agregando os grafos independentes dos projetos informados."""
    projetos = list(projetos)
    resultados = []
    existentes = set()
    for projeto, grafo, canvases, *resto in projetos:
        existentes.update(_ids(grafo, canvases))
        try:
            resultado = montar(grafo, canvases, tarefa, agora=agora, specs=resto[0] if resto else None)
        except ErroKG as e:
            if getattr(e, "codigo", "") == "TAREFA_DESCONHECIDA":
                continue
            raise
        resultados.append(_com_projeto(resultado, projeto))
    if not resultados:
        tid, _ = tarefas.id_tarefa(tarefa)
        raise tarefas._erro("TAREFA_DESCONHECIDA", f"nenhum nó, canvas ou registro da tarefa {tid}", "tarefa",
                            f"Tarefas existentes: {', '.join(sorted(existentes)) or 'nenhuma'}")
    return combinar(resultados)


def listar_multiplos(projetos):
    """Índice único de tarefas presentes em todos os projetos."""
    projetos = list(projetos)
    ids = set()
    for _projeto, grafo, canvases, *_ in projetos:
        ids.update(_ids(grafo, canvases))
    saida = []
    for tid in ids:
        try:
            d = montar_multiplos(projetos, tid)
        except ErroKG:
            continue
        saida.append(dict(_linha_indice(tid, d), projetos=d.get("projetos", [])))
    saida.sort(key=lambda d: (d["periodo"]["ate"] or "", d["tarefa"]), reverse=True)
    return saida


def markdown(dados, projeto, base_url="http://127.0.0.1:8765"):
    """Markdown seguro de texto, com limites nos grupos e links locais absolutos."""
    base_url = base_url or "http://127.0.0.1:8765"
    def base_do(projeto_item):
        sufixo = (quote(projeto_item, safe="") + "/") if projeto_item else ""
        return base_url.rstrip("/") + "/" + sufixo

    base = base_do(projeto)
    tid = quote(dados["tarefa"], safe="")
    linhas = [f"# Tarefa {dados['tarefa']}", ""]
    periodo = dados["periodo"]
    linhas.append(f"**Período:** {periodo['desde'] or 'desconhecido'} — {periodo['ate'] or 'desconhecido'}")
    linhas.append(f"**Autores:** {', '.join(dados['autores']) or 'não registrados'}")
    reg = dados.get("registro") or {}
    if reg.get("estado"):
        linhas.append(f"**Estado:** {reg['estado']}")
    linhas.append(f"**Contagens:** {dados['contagens']['nos']} nós, {dados['contagens']['obsoletos']} obsoletos, "
                  f"{dados['contagens']['arestas']} arestas, {dados['contagens']['canvases']} canvases, "
                  f"{dados['contagens'].get('specs', 0)} specs")
    linhas.extend(["", f"[Abrir página da tarefa]({base}tarefa.html?t={tid})"])
    for grupo in ("decisoes", "regrasEFluxos", "conhecimento"):
        itens = dados[grupo]
        linhas.extend(["", f"## {ROTULOS[grupo]} ({len(itens)})"])
        for item in itens[:LIMITE_MARKDOWN]:
            linhas.extend(["", f"### {item['titulo']}",
                           f"- ID: `{item['id']}`",
                           f"- Resumo: {item.get('resumo', '')}",
                           f"- Fonte: {item['fontes'][0].get('caminho') or item['fontes'][0].get('url') or item['fontes'][0].get('referencia', 'não registrada')}"
                           if item.get("fontes") else "- Fonte: não registrada"])
        if len(itens) > LIMITE_MARKDOWN:
            linhas.extend(["", f"_Exibidos {LIMITE_MARKDOWN} de {len(itens)}; veja todos no grafo._",
                            f"[Ver nós da tarefa]({base_do(itens[0].get('projeto') or projeto)}index.html#tags={quote(dados['tag'], safe='')})"])
    linhas.extend(["", f"## Canvases ({len(dados['canvases'])})"])
    for c in dados["canvases"]:
        linhas.append(f"- [{c['titulo']}]({base_do(c.get('projeto') or projeto)}index.html#c={quote(c['id'], safe='')})")
    specs = dados.get("specs", [])
    linhas.extend(["", f"## Specs ({len(specs)})"])
    for sp in specs:
        origem = "vinculada" if sp.get("vinculada") else "citada pelos requisitos"
        if not sp.get("existe", True):
            origem += ", não existe mais"
        linhas.append(f"- [{sp['capacidade']}]({base_do(sp.get('projeto') or projeto)}changes.html#spec="
                      f"{quote(sp['capacidade'], safe='')}) — {origem}"
                      + (f"; {len(sp['citam'])} requisito(s) citam nós da tarefa" if sp.get("citam") else ""))
    linhas.extend(["", f"## Pendentes ({len(dados['pendentes'])})"])
    for item in dados["pendentes"]:
        linhas.append(f"- `{item['id']}` — {item['titulo']} ({item['status']})")
    if reg.get("sinteses"):
        linhas.extend(["", "## Sínteses"])
        linhas.extend(f"- `{i}`" for i in reg["sinteses"])
    return "\n".join(linhas).rstrip() + "\n"
