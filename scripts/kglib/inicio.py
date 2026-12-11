"""Painel da tela inicial do visualizador: a atividade recente do projeto, a partir do diário de escritas.

O servidor lê o grafo e o diário e devolve só o resumo (alguns KB), para a home abrir rápido no celular sem baixar o
`graph.json` inteiro. Só leitura.
"""

from collections import Counter
from datetime import timedelta
from urllib.parse import quote

from . import ciclo, diario

DIAS_PADRAO = 14
RECENTES = 15


def _titulo_no(nos, id_):
    no = nos.get(id_)
    return (no or {}).get("titulo") or id_


def _item_recente(item, nos, arestas, canvases):
    nat, id_ = item["natureza"], item["id"]
    tipo, titulo, alvo = "", id_, None
    if nat == "no":
        tipo = id_.split(":", 1)[0]
        titulo = _titulo_no(nos, id_)
        alvo = "sel=" + quote(id_, safe="")
    elif nat == "aresta":
        partes = id_.split("|")
        if len(partes) == 3:
            tipo = partes[1]
            titulo = f"{_titulo_no(nos, partes[0])} → {partes[1]} → {_titulo_no(nos, partes[2])}"
            if partes[0] in nos:
                alvo = "sel=" + quote(partes[0], safe="")
    elif nat == "canvas":
        tipo = "canvas"
        titulo = (canvases.get(id_) or {}).get("titulo") or id_
        alvo = "c=" + quote(id_, safe="")
    saida = {"id": id_, "natureza": nat, "tipo": tipo, "titulo": titulo, "operacoes": item["operacoes"],
             "eventos": item["eventos"], "ultimo": item["ultimo"], "por": item.get("por"), "tarefa": item.get("tarefa"),
             "removido": item["removido"]}
    saida["link"] = None if item["removido"] or not alvo else "index.html#" + alvo
    return saida


def _top(contador, n):
    return [{"nome": k, "eventos": v} for k, v in sorted(contador.items(), key=lambda kv: (-kv[1], kv[0]))[:n]]


def painel(dir_dados, agora=None, dias=DIAS_PADRAO):
    """{geradoEm, totais, porDia, semana, porDominio, porAgente, porTarefa, recentes} dos últimos `dias` dias (UTC)."""
    agora = agora or ciclo.agora_dt()
    hoje = agora.date()
    inicio_janela = hoje - timedelta(days=dias - 1)
    desde = agora.replace(hour=0, minute=0, second=0, microsecond=0) - timedelta(days=dias - 1)
    nos, arestas, canvases = diario._contexto(dir_dados)
    eventos = diario.ler_eventos(dir_dados / "diario", desde, agora + timedelta(seconds=1))

    por_dia = {(inicio_janela + timedelta(days=i)).isoformat(): Counter() for i in range(dias)}
    limite_semana = agora - timedelta(days=7)
    limite_anterior = agora - timedelta(days=14)
    semana, anterior = [], 0
    for e in eventos:
        dia = e["em"][:10]
        if dia in por_dia:
            por_dia[dia][e.get("natureza") or "no"] += 1
        quando = ciclo.parse_data(e["em"])
        if quando >= limite_semana:
            semana.append(e)
        elif quando >= limite_anterior:
            anterior += 1
    if dias < 14:  # a semana anterior sai da janela: lê o diário dela à parte
        anterior = len(diario.ler_eventos(dir_dados / "diario", limite_anterior, limite_semana))

    dominios, agentes, tarefas = Counter(), Counter(), Counter()
    for e in semana:
        for d in diario._dominios_do_evento(e, nos, arestas, canvases):
            dominios[d] += 1
        if e.get("por"):
            agentes[e["por"]] += 1
        if e.get("tarefa"):
            tarefas[e["tarefa"]] += 1

    itens = {}
    for e in eventos:  # cronológico: o último evento de cada item vence
        chave = (e.get("natureza"), e["id"])
        item = itens.setdefault(chave, {"id": e["id"], "natureza": e.get("natureza"), "operacoes": [], "eventos": 0})
        item["eventos"] += 1
        item["ultimo"], item["por"], item["tarefa"] = e["em"], e.get("por"), e.get("tarefa")
        if e["operacao"] not in item["operacoes"]:
            item["operacoes"].append(e["operacao"])
    for (nat, id_), item in itens.items():
        item["removido"] = not diario._existe({"natureza": nat, "id": id_}, nos, arestas, canvases)
    recentes = sorted(itens.values(), key=lambda i: (i["ultimo"], i["id"]), reverse=True)[:RECENTES]

    return {
        "geradoEm": ciclo.formatar(agora),
        "dias": dias,
        "totais": {"nos": len(nos), "arestas": len(arestas), "canvases": len(canvases)},
        "porDia": [{"dia": dia, "eventos": sum(c.values()), "porNatureza": {n: c.get(n, 0) for n in diario.NATUREZAS}}
                   for dia, c in por_dia.items()],
        "semana": {
            "eventos": len(semana),
            "anterior": anterior,
            "itens": len({(e.get("natureza"), e["id"]) for e in semana}),
            "criados": sum(1 for e in semana if e["operacao"] == "criar"),
            "agentes": len(agentes),
        },
        "porDominio": _top(dominios, 6),
        "porAgente": _top(agentes, 5),
        "porTarefa": _top(tarefas, 5),
        "recentes": [_item_recente(i, nos, arestas, canvases) for i in recentes],
    }
