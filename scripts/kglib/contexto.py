"""Briefing de contexto para agentes: o que o kg sabe sobre a tarefa, dentro de um orçamento.

`montar` é uma função pura (não lê disco, não grava nada): recebe o grafo e o corpus de canvases já carregados e
devolve o pacote {nos, relacoes, secoes, atencao, lacunas, omitidos, tokensEstimados, ...}. Os hooks de início de
sessão dos agentes reusam `montar` e `formatar_texto` com um orçamento próprio.

Spec: openspec grafo-conhecimento/contexto-agente; decisões em briefing-contexto-agente/design.md.
"""

import json
import math
from pathlib import Path
import posixpath

from . import ErroKG
from . import busca, ciclo, modelo

ORCAMENTO_PADRAO = 3000
ORCAMENTO_MIN = 500
ORCAMENTO_MAX = 20000
CARACTERES_POR_TOKEN = 4

PESOS = {
    "arquivoExato": 0.8,
    "arquivoDiretorio": 0.4,
    "tarefa": 0.5,
    "vizinho": 0.5,        # × pontuação do nó de origem × proximidade da aresta
    "canvas": 0.8,         # canvases competem no mesmo ranking, um pouco abaixo dos nós
    "extraido": 0.5,       # nós gerados por extração valem menos que conhecimento escrito por agentes
}
SEMENTES_VIZINHANCA = 8     # só os nós mais bem ranqueados puxam vizinhos
MAX_EXTRAIDOS = 5           # além disso, nós extraídos viram só uma contagem (não afogam o pacote)
LIMITE_CANDIDATOS = 60
TAM_RESUMO = 240
TAM_TRECHO = 200
TAM_TITULO_OMITIDO = 70
MAX_OMITIDOS = 60
RESERVA_OMITIDOS = 0.12     # parte do orçamento reservada à lista de omitidos quando algo não couber
SOBRECUSTO = 60             # chaves e colchetes do envelope
MAX_NOS_SUSPEITOS_CANVAS = 10
TAG_EXTRAIDO = "extraido"
VIZINHOS_POR_SEMENTE = 3
SEMENTE_MIN = 0.5           # só semeia vizinhança quem tem ao menos 50% da maior pontuação
CITADOS_CANVAS = 0.3        # nós citados por canvases bem ranqueados entram com 0.3 × a pontuação do canvas
CANVASES_BEM_RANQUEADOS = 3
RELEVANCIA_MIN = 0.2        # pontuação normalizada mínima de um candidato da consulta
MAX_ATENCAO = 15
PALAVRAS_VAZIAS = frozenset("""de da do das dos na no nas nos em por para com o a os as e um uma uns umas ao aos à às
pelo pela pelos pelas que se ou the of in to for and on an at by with from is are""".split())


class ErroContexto(ErroKG):
    """Erro de uso do briefing, com código estável e dica."""

    def __init__(self, codigo, mensagem, dica=""):
        self.codigo, self.mensagem, self.dica = codigo, mensagem, dica
        super().__init__(mensagem + (f" — {dica}" if dica else ""))

    def como_dict(self):
        return {"codigo": self.codigo, "mensagem": self.mensagem, "caminho": "", "dica": self.dica}


# ------------------------------------------------------------------ entradas

def _lista(valor):
    if valor is None:
        return []
    if isinstance(valor, str):
        valor = [valor]
    return [str(v).strip() for v in valor if str(v).strip()]


def sem_palavras_vazias(consulta):
    """Tira artigos, preposições e conjunções (PT/EN) da consulta: não são termos de busca nem lacunas."""
    palavras = [w for w in str(consulta or "").split() if busca.normalizar(w).strip() not in PALAVRAS_VAZIAS]
    return " ".join(palavras)


def normalizar_orcamento(orcamento):
    if orcamento in (None, ""):
        return ORCAMENTO_PADRAO
    try:
        n = int(orcamento)
    except (TypeError, ValueError):
        raise ErroContexto("CONTEXTO_ORCAMENTO_INVALIDO", f"orçamento inválido: {orcamento!r}",
                           f"informe um inteiro de {ORCAMENTO_MIN} a {ORCAMENTO_MAX} (tokens estimados)")
    return max(ORCAMENTO_MIN, min(ORCAMENTO_MAX, n))


def normalizar_arquivo(arquivo, raiz=None):
    """Caminho informado → (forma canônica relativa ao workspace, dentro_do_workspace).

    Absoluto dentro de `raiz` é relativizado; absoluto fora dele (ou sem `raiz`) devolve o caminho como veio e
    `dentro_do_workspace=False`. O prefixo legado 'enginex-projects/' é removido. Vazio devolve (None, True)."""
    a = str(arquivo).strip().replace("\\", "/")
    if a.startswith("/"):
        try:
            a = str(Path(a).resolve().relative_to(Path(raiz).resolve())) if raiz is not None else None
        except ValueError:
            a = None
        if a is None:
            return str(arquivo).strip(), False
    a = posixpath.normpath(a) if a else ""
    if a in ("", "."):
        return None, True
    if a.startswith("enginex-projects/"):
        a = a[len("enginex-projects/"):]
    return a, True


def _caminhos_fonte(fonte):
    """Formas canônicas em que uma fonte local pode ser citada: 'repo/caminho' e o caminho puro (docs/workspace)."""
    cam = fonte.get("caminho")
    if not cam or fonte.get("tipo") not in ("codigo", "doc"):
        return []
    cam = posixpath.normpath(cam.replace("\\", "/")).lstrip("/")
    repo = fonte.get("repo")
    formas = [cam]
    if repo and repo != "workspace":
        formas = [f"{repo}/{cam}"]
    return formas


def _afinidade(arquivo, no):
    """'exato' | 'diretorio' | None: como as fontes do nó citam o arquivo."""
    melhor = None
    pasta = posixpath.dirname(arquivo)
    for f in no.get("fontes", []) or []:
        for forma in _caminhos_fonte(f):
            if forma == arquivo:
                return "exato"
            # arquivo informado é um diretório que contém a fonte, ou a fonte está na mesma pasta do arquivo
            if forma.startswith(arquivo.rstrip("/") + "/") or (pasta and posixpath.dirname(forma) == pasta):
                melhor = "diretorio"
    return melhor


# ------------------------------------------------------------------ forma compacta

def _cortar(texto, limite):
    texto = " ".join(str(texto or "").split())
    return texto if len(texto) <= limite else texto[:limite - 1].rstrip() + "…"


def fonte_principal(no):
    """Fonte mais útil para conferir: a primeira de código, senão a primeira (texto 'repo:caminho[:ini-fim]')."""
    fs = no.get("fontes", []) or []
    f = next((x for x in fs if x.get("tipo") == "codigo"), fs[0] if fs else None)
    if not f:
        return None
    alvo = f.get("url") or f.get("referencia") or f"{f.get('repo', 'workspace')}:{f.get('caminho')}"
    if f.get("linhas"):
        alvo += f":{f['linhas'][0]}-{f['linhas'][1]}"
    return alvo


def _no_compacto(no, status, motivos):
    d = {"id": no["id"], "tipo": no["tipo"], "titulo": no["titulo"], "resumo": _cortar(no.get("resumo"), TAM_RESUMO),
         "status": status}
    if no.get("dominio"):
        d["dominio"] = no["dominio"]
    fonte = fonte_principal(no)
    if fonte:
        d["fonte"] = fonte
    if TAG_EXTRAIDO in no.get("tags", []):
        d["extraido"] = True
    d["motivo"] = motivos
    return d


def _custo(obj):
    return len(json.dumps(obj, ensure_ascii=False, separators=(",", ":"))) + 1


def tokens(caracteres):
    return math.ceil(caracteres / CARACTERES_POR_TOKEN)


# ------------------------------------------------------------------ candidatos e ranking

def _candidatos(grafo, canvases, sinonimos, consulta, arquivos, tarefa, agora):
    """Pontuação combinada por nó e por canvas, mais lacunas de termos. Devolve (nos, pont, canvases, ausentes)."""
    nos = {n["id"]: n for n in grafo["nos"] if n["ciclo"]["status"] != "obsoleto"}
    pont = {}      # id do nó → {"score": x, "motivos": [...]}
    canv = {}      # id do canvas → {"score": x, "resultado": r}
    ausentes, abaixo = [], set()

    def somar(nid, valor, motivo):
        p = pont.setdefault(nid, {"score": 0.0, "motivos": []})
        p["score"] += valor
        if motivo not in p["motivos"]:
            p["motivos"].append(motivo)

    if consulta:
        # sem corte por cobertura total: linguagem natural raramente tem todos os termos num só nó
        res = busca.buscar_tudo(grafo, consulta, canvases=canvases, sinonimos=sinonimos, agora=agora,
                                limite=LIMITE_CANDIDATOS, sem_corte=True)
        ausentes = list(res["termosAusentes"])
        nq = res.get("nTermos") or 1
        efetivo = lambda r: r["pontuacao"] * r["cobertura"] / nq
        maximo = max((efetivo(r) for r in res["resultados"]), default=0) or 1.0
        minimo = -(-nq // 2)  # metade dos termos, arredondada para cima (1–2 termos: basta 1)
        for r in res["resultados"]:
            norma = min(1.0, efetivo(r) / maximo)
            if r["cobertura"] < minimo or norma < RELEVANCIA_MIN:
                abaixo.add((r["natureza"], r["id"]))
                continue
            if r["natureza"] == "no":
                if r["id"] in nos:
                    somar(r["id"], norma, "consulta")
            elif r.get("estado") != "obsoleto":
                canv[r["id"]] = {"score": norma * PESOS["canvas"], "resultado": r}
        # nós citados pelos canvases mais bem ranqueados entram com peso baixo
        melhores = sorted(canv, key=lambda c: (-canv[c]["score"], c))[:CANVASES_BEM_RANQUEADOS]
        docs = {c["id"]: c for c in canvases or []}
        for cid in melhores:
            for nid in docs.get(cid, {}).get("nos", []):
                if nid in nos:
                    somar(nid, CITADOS_CANVAS * canv[cid]["score"], f"citado no canvas {cid}")

    for arq in arquivos:
        for nid, no in nos.items():
            af = _afinidade(arq, no)
            if af == "exato":
                somar(nid, PESOS["arquivoExato"], "arquivo")
            elif af == "diretorio":
                somar(nid, PESOS["arquivoDiretorio"], "diretorio")

    tag = modelo.tag_tarefa(tarefa)
    if tag:
        for nid, no in nos.items():
            if tag in no.get("tags", []):
                somar(nid, PESOS["tarefa"], "tarefa")

    for nid, p in pont.items():
        if TAG_EXTRAIDO in nos[nid].get("tags", []):
            p["score"] *= PESOS["extraido"]
    return nos, pont, canv, ausentes, abaixo


def _vizinhos(grafo, nos, pont, agora, tipos_validos):
    """Vizinhos diretos (até 3 por semente, pela proximidade) dos nós mais bem ranqueados.

    Só semeia quem tem ao menos 50% da maior pontuação; o vizinho vale 0.5 × pontuação da origem × proximidade."""
    graus = modelo.graus(grafo)
    ordem = sorted(pont, key=lambda i: (-pont[i]["score"], -graus.get(i, 0), i))
    maior = pont[ordem[0]]["score"] if ordem else 0
    sementes = [i for i in ordem if pont[i]["score"] >= SEMENTE_MIN * maior][:SEMENTES_VIZINHANCA]
    novos = {}
    for nid in sementes:
        origem = pont[nid]["score"]
        vs = [v for v in busca.vizinhos(grafo, nid, profundidade=1, agora=agora, tipos_validos=tipos_validos)
              if v["no"]["id"] in nos]
        vs.sort(key=lambda v: (-v["aresta"]["proximidade"], v["no"]["id"]))
        for v in vs[:VIZINHOS_POR_SEMENTE]:
            vid = v["no"]["id"]
            valor = PESOS["vizinho"] * origem * v["aresta"]["proximidade"]
            if TAG_EXTRAIDO in nos[vid].get("tags", []):
                valor *= PESOS["extraido"]
            atual = novos.get(vid)
            if atual is None or valor > atual[0]:
                novos[vid] = (valor, nid)
    for vid, (valor, via) in sorted(novos.items()):
        motivo = f"vizinho de {via}"
        if vid in pont:
            if valor > pont[vid]["score"]:
                pont[vid]["score"] = valor
                pont[vid]["motivos"].append(motivo)
        else:
            pont[vid] = {"score": valor, "motivos": [motivo]}
    return graus


def _secoes_canvas(r):
    """Entradas compactas de `secoes` de um resultado de canvas da busca."""
    base = {"canvas": r["id"], "canvasTitulo": r["titulo"], "estado": r.get("estado", "atual")}
    ss = r.get("secoes") or []
    if not ss:
        return [dict(base, trecho=_cortar(r.get("trecho"), TAM_TRECHO), link=r["link"])]
    return [dict(base, secao=s["id"], titulo=s["titulo"], trecho=_cortar(s["trecho"], TAM_TRECHO), link=s["link"])
            for s in ss]


def _relacoes_entre(arestas_por_no, nid, selecionados, agora):
    """Arestas não obsoletas entre `nid` e os já selecionados (forma compacta)."""
    saida = []
    for a in arestas_por_no.get(nid, []):
        outro = a["destino"] if a["origem"] == nid else a["origem"]
        if outro in selecionados:
            saida.append(a)
    return saida


def _aresta_compacta(a, agora):
    d = {"id": a["id"], "origem": a["origem"], "tipo": a["tipo"], "destino": a["destino"],
         "descricao": _cortar(a.get("descricao"), TAM_RESUMO), "proximidade": a["proximidade"]}
    st = ciclo.status_efetivo(a, agora)
    if st != "ativo":
        d["status"] = st
    return d


def _preencher(itens, arestas_por_no, orcamento, agora):
    """Preenche na ordem de relevância até o orçamento. Cada nó traz suas relações com os já escolhidos.

    Devolve (escolhidos, relacoes, secoes, restantes)."""
    gasto = SOBRECUSTO
    escolhidos, relacoes, secoes, ids = [], [], [], set()
    for i, it in enumerate(itens):
        if it["natureza"] == "no":
            novas = [_aresta_compacta(a, agora) for a in _relacoes_entre(arestas_por_no, it["id"], ids, agora)]
            custo = _custo(it["compacto"]) + sum(_custo(a) for a in novas)
        else:
            novas = []
            custo = sum(_custo(s) for s in it["secoes"])
        if gasto + custo > orcamento:
            return escolhidos, relacoes, secoes, itens[i:], gasto
        gasto += custo
        if it["natureza"] == "no":
            ids.add(it["id"])
            escolhidos.append(it)
            relacoes.extend(novas)
        else:
            escolhidos.append(it)
            secoes.extend(it["secoes"])
    return escolhidos, relacoes, secoes, [], gasto


# ------------------------------------------------------------------ atenção e lacunas

def _atencao(grafo, nos_pacote, relacoes, canvases_pacote, canvases_docs, nos_todos, agora):
    """Itens do pacote a confirmar na fonte. Compacta (nada repete o que já está em `nos`/`relacoes`), com os suspeitos
    antes dos vencidos, no máximo MAX_ATENCAO. Devolve (itens, quantos não coube)."""
    suspeitos, vencidos = [], []
    for no, status in nos_pacote:
        if status in ("vencido", "suspeito"):
            d = {"id": no["id"], "natureza": "no", "status": status}
            if no["ciclo"].get("divergencias"):  # inclui 'dependencia: X' da suspeita propagada
                d["divergencias"] = list(no["ciclo"]["divergencias"])
            (suspeitos if status == "suspeito" else vencidos).append(d)
    arestas = {a["id"]: a for a in grafo["arestas"]}
    for r in relacoes:
        a = arestas.get(r["id"])
        if a is not None and ciclo.status_efetivo(a, agora) == "suspeito":
            d = {"id": a["id"], "natureza": "aresta", "status": "suspeito"}
            if a["ciclo"].get("divergencias"):
                d["divergencias"] = list(a["ciclo"]["divergencias"])
            suspeitos.append(d)
    for cid in canvases_pacote:
        doc = canvases_docs.get(cid)
        if not doc:
            continue
        sus = []
        for nid in doc.get("nos", []):
            no = nos_todos.get(nid)
            if no is not None and ciclo.status_efetivo(no, agora) == "suspeito":
                sus.append({"id": nid, "conferir": fonte_principal(no),
                            "divergencias": list(no["ciclo"].get("divergencias", []))})
        if sus or doc.get("estado") == "desatualizado":
            suspeitos.append({"id": cid, "natureza": "canvas", "estado": doc.get("estado", "atual"),
                              "nosSuspeitos": sus[:MAX_NOS_SUSPEITOS_CANVAS]})
    todos = suspeitos + vencidos
    return todos[:MAX_ATENCAO], max(0, len(todos) - MAX_ATENCAO)


def _lacunas(termos_ausentes, arquivos, nos, fora=()):
    sem = [arq for arq in arquivos if not any(_afinidade(arq, n) for n in nos.values())]
    r = {"termos": termos_ausentes, "arquivos": sem}
    if fora:  # fora do workspace: o kg não tem como citá-los, então não há o que registrar
        r["foraDoWorkspace"] = list(fora)
    return r


# ------------------------------------------------------------------ montagem

def montar(grafo, canvases=None, sinonimos=None, consulta=None, arquivos=None, tarefa=None, orcamento=None,
           agora=None, tipos_validos=None, raiz=None):
    """Pacote de contexto para a tarefa. Determinístico para a mesma entrada e o mesmo grafo.

    `canvases`: corpus no formato de `busca.textos_canvas` (inclui id, titulo, nos, estado). Nada é lido do disco nem
    gravado; `raiz` serve só para relativizar caminhos absolutos em `arquivos`."""
    consulta_original = " ".join(str(consulta or "").split())
    consulta = sem_palavras_vazias(consulta_original)
    entrada, arquivos, fora = _lista(arquivos), [], []
    for x in entrada:
        caminho, dentro = normalizar_arquivo(x, raiz)
        if caminho and dentro and caminho not in arquivos:
            arquivos.append(caminho)
        elif caminho and not dentro and caminho not in fora:
            fora.append(caminho)
    tarefa = str(tarefa).strip() if tarefa else ""
    if not (consulta or arquivos or fora or modelo.tag_tarefa(tarefa)):
        raise ErroContexto("CONTEXTO_ENTRADA_VAZIA", "informe ao menos um de consulta, arquivos ou tarefa",
                           "descreva a tarefa em 'consulta' ou passe os arquivos que vai tocar em 'arquivos'")
    orcamento = normalizar_orcamento(orcamento)
    agora = agora or ciclo.agora_dt()
    canvases = canvases or []
    docs_canvas = {c["id"]: c for c in canvases}

    nos, pont, canv, ausentes, abaixo = _candidatos(grafo, canvases, sinonimos, consulta, arquivos, tarefa, agora)
    graus = _vizinhos(grafo, nos, pont, agora, tipos_validos)
    # abaixo da relevância: só os que não voltaram por arquivo, tarefa ou vizinhança (nem entram em omitidos)
    abaixo_n = len([1 for nat, i in abaixo if (nat == "no" and i not in pont) or (nat == "canvas" and i not in canv)])

    arestas_por_no = {}
    for a in grafo["arestas"]:
        if a["ciclo"]["status"] == "obsoleto" or a["origem"] not in nos or a["destino"] not in nos:
            continue
        arestas_por_no.setdefault(a["origem"], []).append(a)
        arestas_por_no.setdefault(a["destino"], []).append(a)
    for lista in arestas_por_no.values():
        lista.sort(key=lambda a: (-a["proximidade"], a["id"]))

    itens, extraidos_fora = [], 0
    n_extraidos = 0
    for nid, p in sorted(pont.items(), key=lambda kv: (-kv[1]["score"], -graus.get(kv[0], 0), kv[0])):
        no = nos[nid]
        if TAG_EXTRAIDO in no.get("tags", []):
            n_extraidos += 1
            if n_extraidos > MAX_EXTRAIDOS:
                extraidos_fora += 1
                continue
        status = ciclo.status_efetivo(no, agora)
        itens.append({"natureza": "no", "id": nid, "score": p["score"], "no": no, "status": status,
                      "titulo": no["titulo"], "compacto": _no_compacto(no, status, p["motivos"])})
    for cid, c in canv.items():
        itens.append({"natureza": "canvas", "id": cid, "score": c["score"], "titulo": c["resultado"]["titulo"],
                      "secoes": _secoes_canvas(c["resultado"])})
    itens.sort(key=lambda it: (-it["score"], 0 if it["natureza"] == "no" else 1, -graus.get(it["id"], 0), it["id"]))

    limite = orcamento * CARACTERES_POR_TOKEN  # o orçamento é em tokens; os custos são em caracteres
    escolhidos, relacoes, secoes, restantes, gasto = _preencher(itens, arestas_por_no, limite, agora)
    if restantes:  # algo ficou de fora: reserva espaço para listar os omitidos
        escolhidos, relacoes, secoes, restantes, gasto = _preencher(
            itens, arestas_por_no, int(limite * (1 - RESERVA_OMITIDOS)), agora)

    omitidos = [{"id": it["id"], "natureza": it["natureza"], "titulo": _cortar(it["titulo"], TAM_TITULO_OMITIDO)}
                for it in restantes]
    folga = limite - gasto
    listados = []
    for o in omitidos[:MAX_OMITIDOS]:
        if _custo(o) > folga:
            break
        folga -= _custo(o)
        listados.append(o)

    nos_pacote = [(it["no"], it["status"]) for it in escolhidos if it["natureza"] == "no"]
    canvases_pacote = sorted({s["canvas"] for s in secoes})
    pacote = {
        "consulta": consulta_original, "arquivos": arquivos, "tarefa": tarefa or None, "orcamento": orcamento,
        "nos": [it["compacto"] for it in escolhidos if it["natureza"] == "no"],
        "relacoes": relacoes,
        "secoes": secoes,
        "omitidos": listados,
        "lacunas": _lacunas(ausentes, arquivos, nos, fora),
    }
    pacote["atencao"], nao_listados = _atencao(grafo, nos_pacote, relacoes, canvases_pacote, docs_canvas, nos, agora)
    if nao_listados:
        pacote["atencaoNaoListados"] = nao_listados
    pacote["tokensEstimados"] = tokens(len(json.dumps(
        {k: pacote[k] for k in ("nos", "relacoes", "secoes", "omitidos")}, ensure_ascii=False, separators=(",", ":"))))
    if len(omitidos) > len(listados):
        pacote["omitidosNaoListados"] = len(omitidos) - len(listados)
    if extraidos_fora:
        pacote["extraidosOmitidos"] = extraidos_fora
    if abaixo_n:
        pacote["abaixoDaRelevancia"] = abaixo_n
    return pacote


# ------------------------------------------------------------------ texto (CLI e hooks)

def formatar_texto(p):
    """Versão legível do pacote, enxuta o bastante para injetar no início de uma sessão."""
    L = []
    cab = [f"consulta: {p['consulta']}"] if p["consulta"] else []
    if p["arquivos"]:
        cab.append("arquivos: " + ", ".join(p["arquivos"]))
    if p["tarefa"]:
        cab.append(f"tarefa: {p['tarefa']}")
    L.append("Contexto do kg (" + "; ".join(cab) + f") ~{p['tokensEstimados']} de {p['orcamento']} tokens")
    for n in p["nos"]:
        marca = {"vencido": " [VENCIDO: confirme na fonte]", "suspeito": " [SUSPEITO: fonte mudou]"}.get(n["status"], "")
        L.append(f"- {n['id']}{marca}\n    {n['titulo']}: {n['resumo']}"
                 + (f"\n    fonte: {n['fonte']}" if n.get("fonte") else ""))
    if p["relacoes"]:
        L.append("Relações:")
        L += [f"  {r['origem']} -{r['tipo']}-> {r['destino']}: {r['descricao']}" for r in p["relacoes"]]
    if p["secoes"]:
        L.append("Seções de canvas:")
        L += [f"  {s['canvas']}" + (f" / {s['titulo']}" if s.get("titulo") else "") + f": {s['trecho']}  ({s['link']})"
              for s in p["secoes"]]
    if p["atencao"]:
        L.append("Atenção (confirme na fonte antes de usar):")
        for a in p["atencao"]:
            if a["natureza"] == "canvas":
                L.append(f"  canvas {a['id']} [{a['estado']}]: nós suspeitos "
                         + (", ".join(f"{s['id']} (conferir {s['conferir']})" for s in a["nosSuspeitos"]) or "nenhum"))
            else:
                L.append(f"  {a['id']} [{a['status']}]"
                         + "".join(f"\n      divergência: {d}" for d in a.get("divergencias", [])))
        if p.get("atencaoNaoListados"):
            L.append(f"  (+{p['atencaoNaoListados']} vencidos não listados; confira as fontes dos nós acima)")
    lac = p["lacunas"]
    if lac["termos"]:
        L.append("Sem ocorrência no kg: " + ", ".join(lac["termos"]))
    if lac["arquivos"]:
        L.append("Arquivos sem conhecimento registrado (registre o que aprender): " + ", ".join(lac["arquivos"]))
    if lac.get("foraDoWorkspace"):
        L.append("Arquivos fora do workspace (o kg não os cobre): " + ", ".join(lac["foraDoWorkspace"]))
    if p["omitidos"]:
        L.append("Omitidos por orçamento (kg_mostrar para nós, canvas_obter para canvases): "
                 + ", ".join(o["id"] + (" [canvas]" if o["natureza"] == "canvas" else "") for o in p["omitidos"])
                 + (f" (+{p['omitidosNaoListados']})" if p.get("omitidosNaoListados") else ""))
    if p.get("abaixoDaRelevancia"):
        L.append(f"+{p['abaixoDaRelevancia']} resultados de baixa relevância não listados; use kg_buscar para ver.")
    if p.get("extraidosOmitidos"):
        L.append(f"+{p['extraidosOmitidos']} nós extraídos de código não listados; refine a consulta ou use kg_buscar.")
    if len(L) == 1:
        L.append("Nada encontrado. Explore e registre o que descobrir.")
    return "\n".join(L)
