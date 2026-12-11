"""Reference runner for the Rust search parity tests (read-only: it never writes to the data it loads).

stdin: {"dir": legacy project dir | "graph", "canvases", "synonyms", "now", "translate", "queries": [...]}
Each query: {"q": text, "filters": {...busca.buscar_tudo kwargs...}, "limit": n, "mode": null|"lexico"|...}
stdout: one envelope per query with the fields the parity tests compare.
"""

import glob
import json
import os
import sys
from pathlib import Path

RAIZ = Path(os.environ["KG_REPO_ROOT"])
sys.path.insert(0, str(RAIZ / "scripts"))
from kglib import busca, ciclo, modelo  # noqa: E402

TIPOS = {"servico": "service", "modulo": "module", "arquivo": "file", "conceito": "concept",
         "regra-negocio": "business-rule", "fluxo": "flow", "evento": "event", "tabela": "table",
         "decisao": "decision", "pesquisa": "research"}


RELACOES = {"depende-de": "depends-on", "chama": "calls", "publica": "publishes", "consome": "consumes",
            "persiste-em": "persists-to", "implementa": "implements", "aplica-regra": "applies-rule",
            "documentado-em": "documented-in", "parte-de": "part-of", "expoe": "exposes",
            "decidido-por": "decided-by", "substitui": "replaces", "relacionado-a": "related-to"}


def novo_id(i):
    t, sep, slug = i.partition(":")
    return f"{TIPOS.get(t, t)}{sep}{slug}" if sep else i


def traduzir(grafo):
    for n in grafo["nos"]:
        n["id"] = novo_id(n["id"])
        n["tipo"] = TIPOS.get(n["tipo"], n["tipo"])
    for a in grafo["arestas"]:
        a["origem"], a["destino"] = novo_id(a["origem"]), novo_id(a["destino"])
        a["tipo"] = RELACOES.get(a["tipo"], a["tipo"])
    # the Rust store returns items ordered by id (the order of the edge descriptions in a snippet)
    grafo["arestas"].sort(key=lambda a: f"{a['origem']}|{a['tipo']}|{a['destino']}")
    return grafo


def carregar(entrada):
    if "dir" in entrada:
        d = Path(entrada["dir"])
        grafo = json.loads((d / "graph.json").read_text(encoding="utf-8"))
        schema = json.loads((d / "schema.json").read_text(encoding="utf-8")) if (d / "schema.json").is_file() else {}
        docs = []
        for f in sorted(glob.glob(str(d / "canvas" / "*.json"))):
            try:
                docs.append(json.loads(Path(f).read_text(encoding="utf-8")))
            except ValueError:
                continue
        return (grafo, [busca.textos_canvas(c) for c in docs], schema.get("sinonimos") or [],
                {c["id"]: busca.autores(c) for c in docs})
    return entrada["graph"], entrada["canvases"], entrada.get("synonyms") or [], {}


def main():
    entrada = json.load(sys.stdin)
    grafo, canvases, sinonimos, autores_canvas = carregar(entrada)
    if entrada.get("translate"):
        grafo = traduzir(grafo)
    agora = ciclo.parse_data(entrada["now"])
    corpora = {}
    saida = []
    for q in entrada["queries"]:
        filtros = dict(q.get("filters") or {})
        if filtros.get("tarefa"):  # servico.buscar: the task tag joins the tag filter
            tarefa = filtros.pop("tarefa")
            filtros["tags"] = list(filtros.get("tags") or []) + [modelo.tag_tarefa(tarefa)]
        filtros.pop("tarefa", None)
        if entrada.get("translate") and filtros.get("tipos"):
            filtros["tipos"] = [TIPOS.get(t, t) for t in filtros["tipos"]]
        if filtros.get("por"):
            filtros["autores_canvas"] = autores_canvas
        obsoletos = bool(filtros.get("incluir_obsoletos")) or "obsoleto" in (filtros.get("status") or [])
        limite = q.get("limit", 20)
        if q.get("mode") in (None, "lexico"):
            cp = corpora.get(obsoletos)
            if cp is None:
                cp = corpora[obsoletos] = busca.corpus(grafo, canvases, sinonimos, incluir_obsoletos=obsoletos)
            pont = busca.pontuar(cp, q["q"])
            r = busca.selecionar(cp, pont, busca.normalizar_filtros(**filtros), limite=limite, agora=agora,
                                 sem_corte=bool(q.get("sem_corte")))
        else:
            r = busca.buscar_tudo(grafo, q["q"], canvases=canvases, sinonimos=sinonimos, agora=agora, limite=limite,
                                  modo=q["mode"], **filtros)
        saida.append({
            "q": q["q"],
            "results": [{"nature": x["natureza"], "id": x["id"], "score": x["pontuacao"], "snippet": x["trecho"],
                         "field": x["campoTrecho"], "link": x["link"], "title": x["titulo"],
                         "coverage": x.get("cobertura"),
                         "sections": [[s["id"], s["titulo"], s["trecho"], s["link"]] for s in x.get("secoes", [])],
                         "reason": x.get("motivo"), "similarity": x.get("similaridade"),
                         "associated": x.get("termosAssociados")} for x in r["resultados"]],
            "missing": r["termosAusentes"], "partial": r["parcial"], "total": r["total"],
        })
    json.dump(saida, sys.stdout, ensure_ascii=False)


main()
