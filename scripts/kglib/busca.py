"""Consultas: busca unificada (nós, canvases e seções), vizinhança, fila de revisão e saúde.

O motor de busca é espelhado em knowledge/viewer/busca.js; mantenha os dois alinhados
(tests/fixtures/kg_busca.json verifica a paridade: ids, ordem, pontuação, trechos e termos ausentes).
Spec: openspec grafo-conhecimento/busca; decisões em busca-unificada/design.md (D1–D6).
"""

from bisect import bisect_left
from collections import Counter, deque
from datetime import timedelta
import math
import re
import unicodedata

from . import ErroKG
from . import ciclo, fontes as mod_fontes

CONFIG = {
    "pesos": {
        "no": {"titulo": 5, "apelidos": 5, "tags": 4, "id": 3, "resumo": 2, "detalhes": 1, "arestas": 1},
        "canvas": {"titulo": 5, "tags": 4, "descricao": 2, "conteudo": 1},
        "secao": {"titulo": 3, "conteudo": 1},
    },
    "expansao": {"exato": 1.0, "sinonimo": 0.8, "prefixo": 0.6, "correcao": 0.4},
    "b": 0.75,
    "k1": 1.2,
    "bonusExato": 1.5,
    "centralidade": 0.05,
    "trecho": 160,
    "trechoAntes": 40,
    "secoesMax": 3,
}

# ordem de preferência do campo do trecho (empate no número de termos casados)
CAMPOS_TRECHO = {
    "no": ("resumo", "detalhes", "arestas", "apelidos", "titulo", "tags"),
    "canvas": ("descricao", "conteudo", "titulo", "tags"),
    "secao": ("conteudo", "titulo"),
}

# radical: plurais PT/EN (design D3). (sufixo, troca, tamanho mínimo do termo)
REGRAS_RADICAL = (
    ("coes", "cao", 5), ("oes", "ao", 5), ("aes", "ao", 5), ("ais", "al", 5), ("eis", "el", 5),
    ("ies", "y", 5), ("gens", "gem", 5), ("ores", "or", 5), ("ares", "ar", 5), ("sses", "ss", 5),
)


_MARCAS = None
_ASTRAL = re.compile("[\U00010000-\U0010FFFF]")


def normalizar(texto):
    """NFKD sem marcas (categoria Unicode M, como /\\p{M}/u em busca.js), em minúsculas."""
    global _MARCAS
    texto = texto or ""
    if texto.isascii():
        return texto.lower()
    if _MARCAS is None:
        _MARCAS = re.compile("[" + "".join(re.escape(chr(c)) for c in range(0x300, 0x10000)
                                          if unicodedata.category(chr(c))[0] == "M") + "]")
    saida = _MARCAS.sub("", unicodedata.normalize("NFKD", texto))
    if _ASTRAL.search(saida):
        saida = "".join(c for c in saida if ord(c) < 0x10000 or unicodedata.category(c)[0] != "M")
    return saida.lower()


_TERMO = re.compile(r"[a-z0-9]+")


def termos(consulta):
    return _TERMO.findall(normalizar(consulta))


def radical(t):
    if len(t) < 4:
        return t
    for suf, troca, minimo in REGRAS_RADICAL:
        if t.endswith(suf):
            return t[:-len(suf)] + troca if len(t) >= minimo else t
    if t.endswith("s") and not t.endswith(("ss", "us", "is")):
        return t[:-1]
    return t


_RADICAIS = {}


def radicais(texto):
    cache = _RADICAIS
    saida = []
    for t in _TERMO.findall(normalizar(texto)):
        r = cache.get(t)
        if r is None:
            r = cache[t] = radical(t)
        saida.append(r)
    return saida


def distancia(a, b, limite):
    """Distância OSA (Damerau restrita) limitada: devolve limite + 1 quando passa do limite."""
    la, lb = len(a), len(b)
    if abs(la - lb) > limite:
        return limite + 1
    ant2 = None
    ant = list(range(lb + 1))
    for i in range(1, la + 1):
        atual = [i] + [0] * lb
        menor = i
        for j in range(1, lb + 1):
            custo = 0 if a[i - 1] == b[j - 1] else 1
            v = min(ant[j] + 1, atual[j - 1] + 1, ant[j - 1] + custo)
            if ant2 is not None and i > 1 and j > 1 and a[i - 1] == b[j - 2] and a[i - 2] == b[j - 1]:
                v = min(v, ant2[j - 2] + 1)
            atual[j] = v
            menor = min(menor, v)
        if menor > limite:
            return limite + 1
        ant2, ant = ant, atual
    return ant[lb] if ant[lb] <= limite else limite + 1


def arredondar(x):
    return math.floor(x * 10000 + 0.5) / 10000


def resumo_no(no, agora):
    return {
        "id": no["id"],
        "tipo": no["tipo"],
        "titulo": no["titulo"],
        "resumo": no["resumo"],
        "status": ciclo.status_efetivo(no, agora),
        "vencido": ciclo.esta_vencido(no, agora),
        "nivel": no["ciclo"]["nivel"],
        "dominio": no.get("dominio"),
    }


SEM_DOMINIO = "sem-dominio"


def dominio_de(no):
    """Domínio do nó para filtros e contagens ('sem-dominio' quando ausente)."""
    return no.get("dominio") or SEM_DOMINIO


def autores(item):
    """Agentes que escreveram o item: quem criou, quem atualizou por último e quem aparece no histórico.

    Vale para nós e arestas (bloco de proveniência + ciclo.historico) e para canvases (criadoPor, atualizadoPor,
    historico)."""
    from .modelo import origem_de

    if "ciclo" in item:
        o, historico = origem_de(item), item["ciclo"].get("historico", [])
    else:
        o, historico = item, item.get("historico", [])
    nomes = {o.get("criadoPor"), o.get("atualizadoPor")} | {h.get("por") for h in historico or []}
    return {n for n in nomes if isinstance(n, str) and n}


def fora_do_caminho(no):
    """Obsoleto ou absorvido por uma síntese de tarefa (`consolidadoEm`): fora da busca e da vizinhança padrão."""
    return no["ciclo"]["status"] == "obsoleto" or bool(no.get("consolidadoEm"))


def _passa_filtros(no, agora, tipos=None, tags=None, repos=None, status=None, dominios=None,
                   incluir_obsoletos=False, por=None):
    st = ciclo.status_efetivo(no, agora)
    if status:
        if st not in status:
            return False
    elif (st == "obsoleto" or no.get("consolidadoEm")) and not incluir_obsoletos:
        return False
    if tipos and no["tipo"] not in tipos:
        return False
    if tags and not set(tags) & set(no.get("tags", [])):
        return False
    if repos and not set(repos) & mod_fontes.repos(no):
        return False
    if dominios and dominio_de(no) not in dominios:
        return False
    if por and not set(por) & autores(no):
        return False
    return True


# ------------------------------------------------------------------ corpus

def textos_canvas(doc):
    """Texto pesquisável de um canvas (formato de canvas/textos.json; o visualizador usa este mesmo formato)."""
    from . import canvas_dsl

    fora = {"secoes", "titulo", "descricao", "tags", "nos", "tema", "apresentacao", "versao"}
    secoes = []
    for s in doc.get("secoes", []) or []:
        secoes.append({
            "id": s.get("id", ""),
            "titulo": s.get("titulo", ""),
            "texto": " ".join(canvas_dsl.textos({k: v for k, v in s.items() if k != "titulo"})),
        })
    return {
        "id": doc["id"],
        "titulo": doc.get("titulo", ""),
        "descricao": doc.get("descricao", "") or "",
        "tags": list(doc.get("tags", []) or []),
        "estado": doc.get("estado", "atual"),
        "nos": list(doc.get("nos", []) or []),
        "texto": " ".join(canvas_dsl.textos({k: v for k, v in doc.items() if k not in fora})),
        "secoes": secoes,
    }


def _mapa_sinonimos(grupos):
    mapa = {}
    for g in grupos or []:
        membros = []
        for termo in g:
            ts = radicais(termo)
            if len(ts) == 1 and ts[0] not in membros:
                membros.append(ts[0])
        for m in membros:
            mapa.setdefault(m, set()).update(x for x in membros if x != m)
    return {k: sorted(v) for k, v in mapa.items()}


_PLURAL = re.compile(r"(?<![a-z0-9])[a-z0-9]{3,}s(?![a-z0-9])")


def _radical_casado(m):
    t = m.group()
    r = _RADICAIS.get(t)
    if r is None:
        r = _RADICAIS[t] = radical(t)
    return r


def contar(texto):
    """Radicais do texto contados (Counter) e o total de termos. Todas as regras de radical terminam em 's',
    então só as palavras com 4+ letras terminadas em 's' passam pelo radical; a contagem fica no Counter (C)."""
    cont = Counter(_TERMO.findall(_PLURAL.sub(_radical_casado, normalizar(texto))))
    return cont, sum(cont.values())


def _somar(*contados):
    cont, total = Counter(), 0
    for c, n in contados:
        cont.update(c)
        total += n
    return cont, total


def _documento(natureza, did, textos, prontos=None):
    """textos: {campo: texto original}. Guarda radicais contados por campo e o tamanho de cada campo."""
    contagens, tamanhos = {}, {}
    prontos = prontos or {}
    for campo in CONFIG["pesos"][natureza]:
        cont, total = prontos[campo] if campo in prontos else contar(textos.get(campo, ""))
        contagens[campo] = cont
        tamanhos[campo] = total
    return {"natureza": natureza, "id": did, "textos": textos, "contagens": contagens, "tamanhos": tamanhos}


def corpus(grafo, canvases=None, sinonimos=None, incluir_obsoletos=False):
    """Monta o corpus em memória. canvases: lista no formato de textos_canvas."""
    nos_ativos = [n for n in grafo["nos"] if incluir_obsoletos or not fora_do_caminho(n)]
    desc = {n["id"]: [] for n in grafo["nos"]}
    desc_ts = {n["id"]: [] for n in grafo["nos"]}
    grau = {n["id"]: 0 for n in grafo["nos"]}
    for a in grafo["arestas"]:
        obsoleta = a["ciclo"]["status"] == "obsoleto"
        ts = None
        for ext in (a["origem"], a["destino"]):
            if ext in desc:
                if not obsoleta:
                    grau[ext] += 1
                if not obsoleta or incluir_obsoletos:
                    if ts is None:
                        ts = contar(a.get("descricao", ""))
                    desc[ext].append(a.get("descricao", ""))
                    desc_ts[ext].append(ts)
    docs = []
    for n in nos_ativos:
        d = _documento("no", n["id"], {
            "titulo": n.get("titulo") or "",
            "apelidos": " · ".join(n.get("apelidos", []) or []),
            "tags": " ".join(n.get("tags", []) or []),
            "id": n["id"],
            "resumo": n.get("resumo") or "",
            "detalhes": n.get("detalhes") or "",
            "arestas": " · ".join(desc[n["id"]]),
        }, prontos={"arestas": _somar(*desc_ts[n["id"]])})
        d["item"] = n
        d["grau"] = grau[n["id"]]
        d["nivel"] = n["ciclo"]["nivel"]
        slug = n["id"].split(":", 1)[-1]
        d["exatos"] = [radicais(n.get("titulo") or ""), radicais(slug)] + [radicais(a) for a in n.get("apelidos", []) or []]
        docs.append(d)
    for c in canvases or []:
        sec_ts = [contar(s.get("texto", "")) for s in c.get("secoes", [])]
        conteudo = " ".join([c.get("texto", "")] + [s.get("texto", "") for s in c.get("secoes", [])]).strip(" ")
        conteudo_ts = _somar(contar(c.get("texto", "")), *sec_ts)
        d = _documento("canvas", c["id"], {
            "titulo": c.get("titulo", ""), "tags": " ".join(c.get("tags", [])),
            "descricao": c.get("descricao", ""), "conteudo": conteudo,
        }, prontos={"conteudo": conteudo_ts})
        d["item"] = c
        d["grau"] = 0
        d["nivel"] = 0
        d["exatos"] = [radicais(c.get("titulo", "")), radicais(c["id"])]
        d["secoes"] = [_documento("secao", s.get("id", ""), {"titulo": s.get("titulo", ""), "conteudo": s.get("texto", "")},
                                  prontos={"conteudo": ts})
                       for s, ts in zip(c.get("secoes", []), sec_ts)]
        docs.append(d)
    vocab = set()
    medias = {}
    for natureza in CONFIG["pesos"]:
        alvos = docs if natureza != "secao" else [s for d in docs for s in d.get("secoes", [])]
        alvos = [d for d in alvos if d["natureza"] == natureza]
        for campo in CONFIG["pesos"][natureza]:
            tams = [d["tamanhos"][campo] for d in alvos if d["tamanhos"][campo] > 0]
            medias[(natureza, campo)] = sum(tams) / len(tams) if tams else 0
        for d in alvos:
            for cont in d["contagens"].values():
                vocab.update(cont)
    return {"docs": docs, "vocab": sorted(vocab), "medias": medias, "sinonimos": _mapa_sinonimos(sinonimos),
            "incluirObsoletos": incluir_obsoletos}


# ------------------------------------------------------------------ pontuação

def _expandir(cp, q):
    """{termo do vocabulário: peso} para o termo q (já em radical). Design D4."""
    pesos = CONFIG["expansao"]
    vocab = cp["vocab"]
    exp = {}

    def por(t, w):
        if w > exp.get(t, 0):
            exp[t] = w

    i = bisect_left(vocab, q)
    if i < len(vocab) and vocab[i] == q:
        por(q, pesos["exato"])
    for s in cp["sinonimos"].get(q, []):
        j = bisect_left(vocab, s)
        if j < len(vocab) and vocab[j] == s:
            por(s, pesos["sinonimo"])
    if len(q) >= 3:
        j = i
        while j < len(vocab) and vocab[j].startswith(q):
            if vocab[j] != q:
                por(vocab[j], pesos["prefixo"])
            j += 1
    if len(q) >= 4:
        k = 1 if len(q) <= 7 else 2
        j = bisect_left(vocab, q[0])
        while j < len(vocab) and vocab[j][0] == q[0]:
            t = vocab[j]
            if t != q and abs(len(t) - len(q)) <= k and distancia(q, t, k) <= k:
                por(t, pesos["correcao"])
            j += 1
    return dict(sorted(exp.items()))


def _tfn(doc, exp, medias):
    natureza = doc["natureza"]
    b = CONFIG["b"]
    total = 0.0
    for campo, peso in CONFIG["pesos"][natureza].items():
        cont = doc["contagens"][campo]
        if not cont:
            continue
        tf = 0.0
        for t, w in exp.items():
            n = cont.get(t)
            if n:
                tf += w * n
        if tf > 0:
            media = medias[(natureza, campo)] or 1
            total += peso * tf / (1 - b + b * doc["tamanhos"][campo] / media)
    return total


def _saturar(idf, tfn):
    k1 = CONFIG["k1"]
    return idf * tfn * (k1 + 1) / (tfn + k1)


def preparar_consulta(cp, consulta):
    """Termos da consulta (normalizados, sem repetir radical) com radical, expansão e idf."""
    vistos, qs = set(), []
    for t in termos(consulta):
        r = radical(t)
        if r in vistos:
            continue
        vistos.add(r)
        qs.append({"termo": t, "radical": r, "exp": _expandir(cp, r)})
    return qs


def pontuar(cp, consulta):
    """Candidatos que casam com ao menos um termo (sem filtros). Design D1/D5."""
    qs = preparar_consulta(cp, consulta)
    docs = cp["docs"]
    vazia = not (consulta or "").strip()
    if not qs:
        cands = [{"doc": d, "cobertura": 0, "cobertos": [], "pontuacao": 0.0} for d in docs] if vazia else []
        return {"termos": qs, "candidatos": cands}
    n_docs = len(docs)
    tfns = []
    for q in qs:
        linha = [_tfn(d, q["exp"], cp["medias"]) if q["exp"] else 0.0 for d in docs]
        df = sum(1 for v in linha if v > 0)
        q["idf"] = math.log(1 + (n_docs - df + 0.5) / (df + 0.5))
        tfns.append(linha)
    alvo = [q["radical"] for q in qs]
    cands = []
    for i, d in enumerate(docs):
        cobertos = [j for j in range(len(qs)) if tfns[j][i] > 0]
        if not cobertos:
            continue
        s = 0.0
        for j in cobertos:
            s += _saturar(qs[j]["idf"], tfns[j][i])
        if any(e == alvo for e in d["exatos"]):
            s *= CONFIG["bonusExato"]
        if d["natureza"] == "no":
            s *= 1 + CONFIG["centralidade"] * math.log(1 + d["grau"])
        cands.append({"doc": d, "cobertura": len(cobertos), "cobertos": cobertos, "pontuacao": arredondar(s)})
    return {"termos": qs, "candidatos": cands}


# ------------------------------------------------------------------ trechos

_PALAVRA = {}


def _eh_palavra(c):
    v = _PALAVRA.get(c)
    if v is None:
        v = _PALAVRA[c] = _TERMO.fullmatch(normalizar(c)) is not None
    return v


def _palavras(texto):
    """[(ini, fim, radical)] das palavras do texto original (índices em code points)."""
    saida, ini = [], None
    marcas = [_eh_palavra(c) for c in texto]
    for i, m in enumerate(marcas + [False]):
        if m and ini is None:
            ini = i
        elif not m and ini is not None:
            saida.append((ini, i, radical(normalizar(texto[ini:i]))))
            ini = None
    return saida, marcas


def _cortar(texto, ini_alvo, marcas):
    tam = CONFIG["trecho"]
    if len(texto) <= tam:
        return 0, len(texto)
    ini = max(0, ini_alvo - CONFIG["trechoAntes"])
    while 0 < ini < len(texto) and marcas[ini - 1] and marcas[ini]:
        ini += 1
    while 0 < ini < ini_alvo and not marcas[ini]:
        ini += 1
    fim = min(len(texto), ini + tam)
    while ini < fim < len(texto) and marcas[fim - 1] and marcas[fim]:
        fim -= 1
    return ini, fim


def _montar_trecho(texto, alvos):
    """alvos: conjunto de radicais a destacar. Devolve o trecho com «» e reticências."""
    texto = re.sub(r"[ \t\n\r\f\v]+", " ", texto or "").strip(" ")
    palavras, marcas = _palavras(texto)
    casadas = [(a, b) for a, b, r in palavras if r in alvos]
    ini, fim = _cortar(texto, casadas[0][0] if casadas else 0, marcas)
    partes, pos = [], ini
    for a, b in casadas:
        if a < ini or b > fim:
            continue
        partes.append(texto[pos:a])
        partes.append("«" + texto[a:b] + "»")
        pos = b
    partes.append(texto[pos:fim])
    corpo = "".join(partes).strip(" ")
    return ("…" if ini > 0 else "") + corpo + ("…" if fim < len(texto) else "")


def _trecho(doc, qs):
    natureza = doc["natureza"]
    melhor, melhor_n = None, 0
    for campo in CAMPOS_TRECHO[natureza]:
        cont = doc["contagens"][campo]
        n = sum(1 for q in qs if any(t in cont for t in q["exp"]))
        if n > melhor_n:
            melhor, melhor_n = campo, n
    if melhor is None:
        campo = {"no": "resumo", "canvas": "descricao", "secao": "conteudo"}[natureza]
        return _montar_trecho(doc["textos"].get(campo, ""), set()), campo
    alvos = set()
    for q in qs:
        alvos.update(q["exp"])
    return _montar_trecho(doc["textos"][melhor], alvos), melhor


# ------------------------------------------------------------------ seleção

FILTROS_DE_NO = ("tipos", "repos", "status", "dominios")


def _passa(doc, agora, f):
    natureza = doc["natureza"]
    if f.get("natureza") and natureza not in f["natureza"]:
        return False
    if natureza == "canvas":
        if any(f.get(k) for k in FILTROS_DE_NO):
            return False
        tags = f.get("tags")
        if f.get("por") and not set(f["por"]) & set((f.get("autoresCanvas") or {}).get(doc["id"], ())):
            return False
        return not tags or bool(set(tags) & set(doc["item"].get("tags", [])))
    return _passa_filtros(doc["item"], agora, tipos=f.get("tipos"), tags=f.get("tags"), repos=f.get("repos"),
                          status=f.get("status"), dominios=f.get("dominios"), incluir_obsoletos=True, por=f.get("por"))


def _secoes(cp, doc, qs):
    if not qs:
        return []
    saida = []
    for idx, s in enumerate(doc.get("secoes", [])):
        cobertos, total = 0, 0.0
        for q in qs:
            v = _tfn(s, q["exp"], cp["medias"]) if q["exp"] else 0.0
            if v > 0:
                cobertos += 1
                total += _saturar(q["idf"], v)
        if cobertos:
            saida.append((cobertos, arredondar(total), idx, s))
    saida.sort(key=lambda x: (-x[0], -x[1], x[2]))
    cid = doc["id"]
    res = []
    for _, _, _, s in saida[:CONFIG["secoesMax"]]:
        trecho, _campo = _trecho(s, qs)
        res.append({"id": s["id"], "titulo": s["textos"]["titulo"], "trecho": trecho, "link": f"#c={cid}&secao={s['id']}"})
    return res


def _resultado(cp, cand, qs, agora):
    doc = cand["doc"]
    trecho, campo = _trecho(doc, qs)
    if doc["natureza"] == "no":
        r = {"natureza": "no", **resumo_no(doc["item"], agora)}
        r.update({"pontuacao": cand["pontuacao"], "trecho": trecho, "campoTrecho": campo, "link": f"#sel={doc['id']}"})
        return r
    c = doc["item"]
    return {"natureza": "canvas", "id": c["id"], "titulo": c.get("titulo", ""), "resumo": c.get("descricao", ""),
            "estado": c.get("estado", "atual"), "tags": c.get("tags", []), "nos": c.get("nos", []),
            "pontuacao": cand["pontuacao"], "trecho": trecho, "campoTrecho": campo, "link": f"#c={c['id']}",
            "secoes": _secoes(cp, doc, qs)}


def _ranking_semantico(cp, qs, consulta, avisos):
    """Candidatos por significado (spec busca-semantica): associações do corpus e, quando configurado, embeddings.

    Devolve [{id, pontuacao, similaridade, termosAssociados}] ordenado, já filtrado ao topo; a fusão com o ranking
    léxico é feita em `selecionar` por ranks recíprocos."""
    from . import semantica

    assoc = semantica.associacoes(cp)
    exp, por_termo = {}, {}
    for q in qs:
        for a, valor in assoc.get(q["radical"], []):
            peso = round(valor * semantica.PESO_ASSOCIACAO, 4)
            if peso > exp.get(a, 0):
                exp[a] = peso
            por_termo.setdefault(q["radical"], []).append(a)
    docs = cp["docs"]
    por_assoc = {}
    if exp:
        tfns, idfs = [], {}
        for a in exp:
            linha = [_tfn(d, {a: exp[a]}, cp["medias"]) for d in docs]
            df = sum(1 for v in linha if v > 0)
            idfs[a] = math.log(1 + (len(docs) - df + 0.5) / (df + 0.5))
            tfns.append((a, linha))
        for i, d in enumerate(docs):
            s, termos = 0.0, []
            for a, linha in tfns:
                v = _saturar(idfs[a], linha[i])
                if v > 0:
                    s += v * exp[a]
                    termos.append(a)
            if s > 0:
                por_assoc[d["id"]] = (arredondar(s), termos)
    cossenos = semantica.similares(cp, consulta, avisos)
    if not por_assoc and not cossenos:
        return []
    # RRF dentro da camada semântica (associações e cosseno têm escalas diferentes, como BM25 e cosseno)
    rank_assoc = {did: i for i, (did, _) in enumerate(sorted(por_assoc.items(), key=lambda x: (-x[1][0], x[0])))}
    rank_cos = {did: i for i, did in enumerate(sorted(cossenos, key=lambda d: (-cossenos[d], d)))}
    uniao = set(rank_assoc) | set(rank_cos)
    saida = []
    for did in uniao:
        s = 1.0 / (semantica.RRF_K + rank_assoc[did] + 1) if did in rank_assoc else 0.0
        s += 1.0 / (semantica.RRF_K + rank_cos[did] + 1) if did in rank_cos else 0.0
        pontuacao, termos = por_assoc.get(did, (0.0, []))
        saida.append({"id": did, "pontuacao": round(s, 6),
                      "similaridade": cossenos.get(did, pontuacao),
                      **({"termosAssociados": termos} if termos else {})})
    saida.sort(key=lambda x: (-x["pontuacao"], x["id"]))
    return saida[:semantica.MAX_SEMANTICOS]


def selecionar(cp, pontuados, filtros=None, limite=20, agora=None, sem_corte=False, semantico=None):
    """Aplica filtros e a regra 'todos os termos primeiro, parciais quando faltar'; monta o envelope.

    `sem_corte` (usado pelo briefing de contexto): não descarta quem não cobre todos os termos; ordena por
    pontuação × cobertura/nº de termos e acrescenta `cobertura` a cada resultado."""
    f = filtros or {}
    agora = agora or ciclo.agora_dt()
    qs = pontuados["termos"]
    cands = [c for c in pontuados["candidatos"] if _passa(c["doc"], agora, f)]
    nq = len(qs)
    maxcob = max((c["cobertura"] for c in cands), default=0)
    if nq and maxcob == nq and not sem_corte and not semantico:
        cands = [c for c in cands if c["cobertura"] == nq]
    cobertos = set()
    for c in cands:
        cobertos.update(c["cobertos"])
    if semantico:
        # quem só o ranking semântico achou entra também, pelos mesmos filtros (spec "Modos de busca")
        docs = {d["id"]: d for d in cp["docs"]}
        ja = {c["doc"]["id"] for c in cands}
        for s in semantico:
            if s["id"] in ja:
                next(c for c in cands if c["doc"]["id"] == s["id"])["semantico"] = s
            elif s["id"] in docs and _passa(docs[s["id"]], agora, f):
                cands.append({"doc": docs[s["id"]], "cobertura": 0, "cobertos": [], "pontuacao": 0.0, "semantico": s})
    if sem_corte and nq:
        cands.sort(key=lambda c: (-c["pontuacao"] * c["cobertura"] / nq, -c["doc"]["nivel"], c["doc"]["id"]))
    elif semantico:
        # fusão RRF (k=60): BM25 e semântico têm escalas diferentes; rank não precisa de calibração (design D1)
        from . import semantica

        pos_lex = {c["doc"]["id"]: i for i, c in enumerate(
            sorted(cands, key=lambda c: (-c["cobertura"], -c["pontuacao"], -c["doc"]["nivel"], c["doc"]["id"])))}
        pos_sem = {s["id"]: i for i, s in enumerate(semantico)}

        def _rrf(c):
            s = 1.0 / (semantica.RRF_K + pos_lex[c["doc"]["id"]] + 1)
            if "semantico" in c:
                s += 1.0 / (semantica.RRF_K + pos_sem[c["semantico"]["id"]] + 1)
            return s

        cands.sort(key=lambda c: (-_rrf(c), c["doc"]["id"]))
    else:
        cands.sort(key=lambda c: (-c["cobertura"], -c["pontuacao"], -c["doc"]["nivel"], c["doc"]["id"]))
    total = len(cands)
    if limite is not None:
        cands = cands[:limite]
    resultados = [_resultado(cp, c, qs, agora) for c in cands]
    if sem_corte:
        for r, c in zip(resultados, cands):
            r["cobertura"] = c["cobertura"]
    if semantico:
        for r, c in zip(resultados, cands):
            s = c.get("semantico")
            r["motivo"] = "ambos" if c["cobertura"] else "semantico"
            if s:
                r["similaridade"] = s["similaridade"]
                if s.get("termosAssociados"):
                    r["termosAssociados"] = s["termosAssociados"]
    return {
        "resultados": resultados,
        "termosAusentes": [q["termo"] for j, q in enumerate(qs) if j not in cobertos],
        "parcial": bool(nq) and maxcob < nq,
        "total": total,
        **({"nTermos": nq} if sem_corte else {}),
    }


def normalizar_filtros(natureza=None, tipos=None, tags=None, repos=None, status=None, dominios=None, por=None,
                       autores_canvas=None, **_):
    """`por`: agentes (autoria do item); `autores_canvas`: {id do canvas: autores}, para aplicar `por` aos canvases."""
    return {k: v for k, v in (("natureza", natureza), ("tipos", tipos), ("tags", tags), ("repos", repos),
                              ("status", status), ("dominios", dominios), ("por", por),
                              ("autoresCanvas", autores_canvas)) if v}


def buscar_tudo(grafo, consulta, canvases=None, sinonimos=None, agora=None, limite=20, incluir_obsoletos=False,
                sem_corte=False, modo=None, **filtros):
    """Busca unificada (nós e canvases). Devolve {resultados, termosAusentes, parcial, total}.

    `modo` (spec busca-semantica): None/`lexico` = comportamento atual; `hibrido` funde o ranking semântico
    (associações do corpus + embeddings configurados) por RRF; `auto` só aplica a camada semântica quando a
    busca léxica é parcial ou tem termos ausentes."""
    if modo not in (None, "lexico", "hibrido", "auto"):
        raise ErroKG(f"modo de busca desconhecido: {modo!r} (use lexico, hibrido ou auto)")
    obsoletos = incluir_obsoletos or "obsoleto" in (filtros.get("status") or [])
    cp = corpus(grafo, canvases, sinonimos, incluir_obsoletos=obsoletos)
    pont = pontuar(cp, consulta)
    env = selecionar(cp, pont, normalizar_filtros(**filtros), limite=limite, agora=agora, sem_corte=sem_corte)
    if modo in ("hibrido", "auto") and not sem_corte:
        if modo == "auto" and not (env["parcial"] or env["termosAusentes"]):
            return env
        avisos, consulta = [], consulta or ""
        sem = _ranking_semantico(cp, pont["termos"], consulta, avisos)
        if sem:
            env = selecionar(cp, pont, normalizar_filtros(**filtros), limite=limite, agora=agora,
                             sem_corte=sem_corte, semantico=sem)
            env["avisos"] = avisos  # provedorIndisponivel e afins; a busca seguiu com o que havia
        elif avisos:
            env["avisos"] = avisos
    return env


def buscar(grafo, consulta, agora=None, limite=20, canvases=None, sinonimos=None, **filtros):
    """Atalho: só nós, como lista (mesma pontuação da busca unificada sobre o mesmo corpus)."""
    filtros["natureza"] = ["no"]
    return buscar_tudo(grafo, consulta, canvases=canvases, sinonimos=sinonimos, agora=agora, limite=limite,
                       **filtros)["resultados"]


def vizinhos(grafo, no_id, profundidade=1, relacoes=None, proximidade_min=0.0,
             incluir_obsoletos=False, agora=None, tipos_validos=None):
    from . import relacoes as mod_relacoes

    agora = agora or ciclo.agora_dt()
    ctx = mod_relacoes.contexto(grafo)
    nos = {n["id"]: n for n in grafo["nos"]}
    if no_id not in nos:
        raise ErroKG(f"nó não encontrado: {no_id!r}")
    if not 1 <= profundidade <= 3:
        raise ErroKG("profundidade deve estar entre 1 e 3")
    adj = {}
    for a in grafo["arestas"]:
        if a["ciclo"]["status"] == "obsoleto" and not incluir_obsoletos:
            continue
        if relacoes and a["tipo"] not in relacoes:
            continue
        if a["proximidade"] < proximidade_min:
            continue
        adj.setdefault(a["origem"], []).append((a, a["destino"], "saida"))
        adj.setdefault(a["destino"], []).append((a, a["origem"], "entrada"))
    visitados = {no_id}
    fila = deque([(no_id, 0)])
    saida = []
    while fila:
        atual, d = fila.popleft()
        if d >= profundidade:
            continue
        for aresta, viz, direcao in sorted(adj.get(atual, []), key=lambda x: -x[0]["proximidade"]):
            if viz in visitados or viz not in nos:
                continue
            if fora_do_caminho(nos[viz]) and not incluir_obsoletos:
                continue
            visitados.add(viz)
            fila.append((viz, d + 1))
            saida.append({
                "profundidade": d + 1,
                "via": atual,
                "aresta": {
                    "id": aresta["id"], "tipo": aresta["tipo"], "direcao": direcao,
                    "descricao": aresta["descricao"], "proximidade": aresta["proximidade"],
                    "status": ciclo.status_efetivo(aresta, agora),
                    **mod_relacoes.anotar(grafo, aresta, tipos_validos, ctx),  # só leitura: nada é gravado
                },
                "no": resumo_no(nos[viz], agora),
            })
    saida.sort(key=lambda v: (v["profundidade"], -v["aresta"]["proximidade"], v["no"]["id"]))
    return saida


def _repos_item(item, nos):
    r = set(mod_fontes.repos(item))
    if "destino" in item:  # aresta (nós também têm 'origem': o bloco de proveniência)
        for ext in (item["origem"], item["destino"]):
            if ext in nos:
                r |= mod_fontes.repos(nos[ext])
    return r


def _dominios_item(item, nos):
    """Domínio do nó; numa aresta, os domínios das duas extremidades."""
    if "destino" in item:
        return {dominio_de(nos[ext]) for ext in (item["origem"], item["destino"]) if ext in nos}
    return {dominio_de(item)}


def pendentes(grafo, agora=None, janela_dias=0, tipos=None, tags=None, repos=None, dominios=None, limite=None, por=None):
    agora = agora or ciclo.agora_dt()
    limite_data = agora + timedelta(days=janela_dias or 0)
    nos = {n["id"]: n for n in grafo["nos"]}
    itens = []
    for natureza, lista in (("no", grafo["nos"]), ("aresta", grafo["arestas"])):
        for item in lista:
            st = ciclo.status_efetivo(item, agora)
            if st == "obsoleto" or item.get("consolidadoEm"):
                continue
            prox = ciclo.parse_data(item["ciclo"]["proximaRevisao"])
            if st == "ativo" and prox > limite_data:
                continue
            if tipos and item["tipo"] not in tipos:
                continue
            if tags and not set(tags) & set(item.get("tags", [])):
                continue
            if repos and not set(repos) & _repos_item(item, nos):
                continue
            if dominios and not set(dominios) & _dominios_item(item, nos):
                continue
            if por and not set(por) & autores(item):
                continue
            atraso = (agora - prox).total_seconds() / 86400
            itens.append({
                "id": item["id"], "natureza": natureza, "tipo": item["tipo"],
                "titulo": item.get("titulo") or item.get("descricao"),
                "status": st, "nivel": item["ciclo"]["nivel"],
                "atrasoDias": round(atraso, 1),
                "proximaRevisao": item["ciclo"]["proximaRevisao"],
                "divergencias": item["ciclo"].get("divergencias", []),
            })
    itens.sort(key=lambda i: (i["status"] != "suspeito", -i["atrasoDias"], i["nivel"], i["id"]))
    return itens[:limite] if limite else itens


def verificar_fontes(grafo, raiz, agora=None, schema=None):
    """Marca como suspeito o que tem fonte alterada/removida; relocaliza blocos movidos.

    Cada nó que passa a suspeito agora propaga a suspeita às arestas e aos dependentes (`ciclo.propagacao` do schema;
    sem schema, o padrão); `propagadas` lista cada item marcado com a origem da dependência."""
    agora = agora or ciclo.agora_dt()
    relatorio = {"suspeitos": [], "movidas": [], "indisponiveis": [], "commitadas": [], "propagadas": []}
    novos = []
    for item in grafo["nos"] + grafo["arestas"]:
        if item["ciclo"]["status"] == "obsoleto":
            continue
        divergencias = []
        for f in item.get("fontes", []):
            estado, novas = mod_fontes.verificar(raiz, f)
            rotulo = f"{f.get('repo', 'workspace')}:{f.get('caminho', '')}"
            if estado == "movida":
                f["linhas"] = novas
                relatorio["movidas"].append({"id": item["id"], "fonte": rotulo, "linhas": novas})
            if estado in ("ok", "movida") and mod_fontes.confirmar_commit(raiz, f):
                relatorio["commitadas"].append({"id": item["id"], "fonte": rotulo, "commit": f.get("commit")})
            elif estado in ("alterada", "removida"):
                divergencias.append(f"{estado}: {rotulo}")
            elif estado == "indisponivel":
                relatorio["indisponiveis"].append({"id": item["id"], "fonte": rotulo})
        if divergencias:
            # divergências de propagação (dependencia: <id>) não contam: a fonte própria é que decide se é novidade
            ja = item["ciclo"]["status"] == "suspeito" and ciclo.divergencias_proprias(item) == divergencias
            if not ja:
                ciclo.marcar_suspeito(item, divergencias, agora)
                if "destino" not in item:
                    novos.append(item["id"])
            relatorio["suspeitos"].append({"id": item["id"], "divergencias": divergencias})
    # depois de marcar todas as fontes, para que um dependente com fonte própria alterada mantenha as duas divergências
    for nid in novos:
        for marcado in ciclo.propagar_suspeita(grafo, nid, schema, agora, causa="fonte alterada"):
            relatorio["propagadas"].append({"id": marcado, "dependencia": nid})
    return relatorio


def persistir_vencidos(grafo, agora=None):
    agora = agora or ciclo.agora_dt()
    marcados = []
    for item in grafo["nos"] + grafo["arestas"]:
        if item["ciclo"]["status"] == "ativo" and ciclo.esta_vencido(item, agora):
            item["ciclo"]["status"] = "vencido"
            marcados.append(item["id"])
    return marcados


GENERICA_MAXIMA_PADRAO = 0.3


def _genericas(grafo, schema):
    """(proporção de arestas ativas genéricas, quantas têm sugestão forte retipável, limite, ..., quantas só se corrigem invertendo a direção) para o relatório de saúde."""
    from . import relacoes

    ativas = [a for a in grafo["arestas"] if a["ciclo"]["status"] != "obsoleto"]
    genericas = [a for a in ativas if a["tipo"] == relacoes.GENERICO]
    ctx = relacoes.contexto(grafo)
    tipos = (schema or {}).get("tiposRelacao")
    notas = [relacoes.anotar(grafo, a, tipos, ctx) for a in genericas]
    corrigiveis = sum(1 for n in notas if n and not n.get("inverterSugestao"))
    invertidas = sum(1 for n in notas if n.get("inverterSugestao"))
    limite = ((schema or {}).get("relacoes") or {}).get("genericaMaxima", GENERICA_MAXIMA_PADRAO)
    return (len(genericas) / len(ativas) if ativas else 0.0), corrigiveis, limite, len(genericas), len(ativas), invertidas



def _autoria(itens):
    """(porAgente, semAutoria): itens criados e revalidados por agente; itens sem autor conhecido."""
    from .modelo import AUTOR_DESCONHECIDO, origem_de

    por_agente, sem = {}, 0
    vazio = {"criados": 0, "revalidados": 0}
    for i in itens:
        criador = origem_de(i).get("criadoPor")
        if not criador or criador == AUTOR_DESCONHECIDO:
            sem += 1
        else:
            por_agente.setdefault(criador, dict(vazio))["criados"] += 1
        # as entradas "criado" (nota de criação, ex.: extração automática) e "distinto" (distinção declarada) não são revalidações
        for revisor in {h.get("por") for h in i["ciclo"].get("historico", [])
                        if h.get("por") and h.get("resultado") not in ("criado", "distinto")}:
            por_agente.setdefault(revisor, dict(vazio))["revalidados"] += 1
    return dict(sorted(por_agente.items())), sem


def atividade_sessao(grafo, canvases, sessao):
    """Tudo que uma sessão criou, atualizou ou revalidou (nós, arestas e canvases), com operação e instante."""
    from .modelo import origem_de

    itens = []
    for natureza, lista in (("no", grafo["nos"]), ("aresta", grafo["arestas"])):
        for item in lista:
            o = origem_de(item)
            if o.get("sessao") == sessao:
                itens.append({"natureza": natureza, "id": item["id"], "operacao": "criado",
                              "em": item["ciclo"]["criadoEm"], "por": o.get("criadoPor")})
            momentos = set()
            for h in item["ciclo"].get("historico", []):
                if h.get("sessao") != sessao or h.get("resultado") == "criado":
                    continue  # a criação já entrou acima, pela proveniência
                momentos.add(h["em"])
                e = {"natureza": natureza, "id": item["id"],
                     "operacao": "atualizado" if h.get("resultado") in ("alterado", "distinto") else "revalidado",
                     "resultado": h.get("resultado"), "em": h["em"], "por": h.get("por")}
                if h.get("nota"):
                    e["nota"] = h["nota"]
                itens.append(e)
            # suspeita propagada por uma escrita desta sessão (fica em suspeitoPor, não no histórico)
            for sp in item["ciclo"].get("suspeitoPor", []):
                if isinstance(sp, dict) and sp.get("sessao") == sessao:
                    itens.append({"natureza": natureza, "id": item["id"], "operacao": "suspeitaPropagada",
                                  "dependencia": sp.get("id"), "causa": sp.get("causa"), "em": sp.get("em"), "por": sp.get("por")})
            # última atualização sem entrada de histórico (só classificação, ou histórico já truncado)
            if o.get("sessaoAtualizacao") == sessao and o.get("atualizadoEm") not in momentos:
                itens.append({"natureza": natureza, "id": item["id"], "operacao": "atualizado",
                              "em": o.get("atualizadoEm"), "por": o.get("atualizadoPor")})
    for doc in canvases or []:
        for h in doc.get("historico", []):
            if h.get("sessao") != sessao:
                continue
            e = {"natureza": "canvas", "id": doc["id"], "operacao": "criado" if h.get("revisao") == 1 else "atualizado",
                 "revisao": h.get("revisao"), "em": h.get("em"), "por": h.get("por")}
            if h.get("nota"):
                e["nota"] = h["nota"]
            itens.append(e)
    itens.sort(key=lambda i: (i.get("em") or "", i["natureza"], i["id"]))
    return {"sessao": sessao, "itens": itens, "total": len(itens),
            "porOperacao": dict(sorted(Counter(i["operacao"] for i in itens).items()))}


def saude(grafo, agora=None, schema=None):
    from .modelo import graus

    agora = agora or ciclo.agora_dt()
    itens = grafo["nos"] + grafo["arestas"]
    por_agente, sem_autoria = _autoria(itens)
    idades = [(agora - ciclo.parse_data(i["ciclo"]["validadoEm"])).total_seconds() / 86400 for i in itens]
    status = Counter(ciclo.status_efetivo(i, agora) for i in itens)
    proporcao, corrigiveis, limite, n_gen, n_ativas, invertidas = _genericas(grafo, schema)
    avisos = []
    if proporcao > limite:
        avisos.append(f"{n_gen} de {n_ativas} arestas ativas ({round(proporcao * 100)}%) são 'relacionado-a', acima do limite de "
                      f"{round(limite * 100)}%; {corrigiveis} têm tipo mais específico sugerido (veja 'tipoSugerido' em kg vizinhos/mostrar "
                      f"e troque com 'kg retipar')" + (f"; outras {invertidas} pedem ligar na direção oposta" if invertidas else ""))
    resultado = {
        "nos": len(grafo["nos"]),
        "arestas": len(grafo["arestas"]),
        "porStatus": dict(sorted(status.items())),
        "porNivel": {str(k): v for k, v in sorted(Counter(i["ciclo"]["nivel"] for i in itens).items())},
        "porTipoNo": dict(sorted(Counter(n["tipo"] for n in grafo["nos"]).items())),
        "porDominio": dict(sorted(Counter(dominio_de(n) for n in grafo["nos"]).items())),
        "porTipoRelacao": dict(sorted(Counter(a["tipo"] for a in grafo["arestas"]).items())),
        "vencidos": status.get("vencido", 0),
        "suspeitos": status.get("suspeito", 0),
        "suspeitosPorPropagacao": sum(1 for i in itens if ciclo.status_efetivo(i, agora) == "suspeito"
                                      and i["ciclo"].get("suspeitoPor")),
        "nuncaRevisados": sum(1 for i in itens if i["ciclo"]["revisoes"] == 0),
        "ilhados": sorted(nid for nid, g in graus(grafo).items() if g == 0),
        "idadeMediaDias": round(sum(idades) / len(idades), 1) if idades else 0,
        "proporcaoGenerica": round(proporcao, 2),
        "genericasCorrigiveis": corrigiveis,
        "genericasInvertidas": invertidas,
        "porAgente": por_agente,
        "semAutoria": sem_autoria,
    }
    if avisos:
        resultado["avisos"] = avisos
    return resultado
