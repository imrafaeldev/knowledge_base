"""Camada semântica da busca (spec grafo-conhecimento/busca-semantica).

Duas fontes: associações NPMI entre radicais aprendidas do próprio corpus (sempre disponíveis, sem dependências) e
um provedor opcional de embeddings (comando local em `KG_EMBEDDINGS_CMD` ou endpoint `/v1/embeddings` em
`KG_EMBEDDINGS_URL`; rede externa só com `KG_EMBEDDINGS_REMOTO=1`). A fusão com o ranking léxico fica em `busca.py`
(ranks recíprocos, k=60). Vetores são cache fora do versionamento, por hash do texto e modelo.
"""

from collections import Counter
from itertools import combinations
import hashlib
import json
import math
import os
from pathlib import Path
import re
import shlex
import subprocess
from urllib.parse import urlsplit
from urllib.request import Request, urlopen

from . import ErroKG

RRF_K = 60
MAX_ASSOCIADOS = 8
MIN_NPMI = 0.3
MIN_COCORRENCIA = 3
PESO_ASSOCIACAO = 0.5  # expansão pesa menos que o termo original (risk: associações espúrias em corpus pequeno)
TIMEOUT = 5  # segundos; estourou, a busca segue só com as associações
MAX_SEMANTICOS = 100  # quantos do ranking semântico entram na fusão (RRF: além disso, o peso é desprezível)
HOSTS_LOCAIS = ("localhost", "127.0.0.1", "::1")

_CACHE = {}  # assinatura do corpus → associações (recalcula quando o corpus muda)


def _assinatura(cp):
    h = hashlib.sha256()
    for d in cp["docs"]:
        h.update(d["id"].encode("utf-8"))
        h.update(json.dumps([sorted(c.items()) for c in d["contagens"].values()], ensure_ascii=False).encode("utf-8"))
        for s in d.get("secoes", []):
            h.update(s["id"].encode("utf-8"))
            h.update(json.dumps([sorted(c.items()) for c in s["contagens"].values()], ensure_ascii=False).encode("utf-8"))
    return h.hexdigest()


_LIXO = re.compile(r"^(?=.*[0-9])[0-9a-f]{4,}$")  # hashes e fragmentos de commit; "add"/"cafe" continuam de fora dele


def _higienico(t):
    """Radicais que podem ser associados: nada de ruído de código (letras soltas, hashes)."""
    return len(t) >= 3 and not _LIXO.match(t)


def associacoes(cp):
    """{radical: [(associado, npmI)]} por coocorrência nos documentos (nós e seções de canvas), determinístico.

    Até MAX_ASSOCIADOS por termo, NPMI >= MIN_NPMI e no mínimo MIN_COCORRENCIA coocorrências (risk do design:
    associações espúrias em corpus pequeno)."""
    chave = _assinatura(cp)
    if chave in _CACHE:
        return _CACHE[chave]
    _CACHE.clear()  # um corpus por processo; recalcula quando a assinatura muda
    docs_rad = []
    for d in cp["docs"]:
        radicais = {t for cont in d["contagens"].values() for t in cont}
        if radicais:
            docs_rad.append(sorted(radicais))
        for s in d.get("secoes", []):
            radicais = {t for cont in s["contagens"].values() for t in cont}
            if radicais:
                docs_rad.append(sorted(radicais))
    n = len(docs_rad)
    freq, pares = {}, Counter()
    for r in docs_rad:
        for t in r:
            if _higienico(t):
                freq[t] = freq.get(t, 0) + 1
        r = [t for t in r if _higienico(t)]
        if len(r) > 1:
            pares.update(combinations(r, 2))  # caminho em C do Counter: milhões de pares em regime de rede local
    saida = {}
    for (a, b), c in pares.items():
        if c < MIN_COCORRENCIA:
            continue
        pab = c / n
        npmI = 1.0 if pab >= 1.0 else math.log(pab / ((freq[a] / n) * (freq[b] / n))) / -math.log(pab)
        if npmI < MIN_NPMI:
            continue
        for x, y in ((a, b), (b, a)):
            saida.setdefault(x, []).append((y, round(npmI, 4)))
    for x, ys in saida.items():
        ys.sort(key=lambda t: (-t[1], t[0]))
        saida[x] = ys[:MAX_ASSOCIADOS]
    _CACHE[chave] = saida
    return saida


# ------------------------------------------------------------------ provedor de embeddings

def _provedor():
    """(tipo, valor, modelo) do provedor configurado: ("cmd", ...), ("url", ...), ("recusado", ...) ou None."""
    cmd = os.environ.get("KG_EMBEDDINGS_CMD")
    url = os.environ.get("KG_EMBEDDINGS_URL")
    modelo = os.environ.get("KG_EMBEDDINGS_MODELO")
    if cmd:
        return ("cmd", cmd, modelo or "local")
    if url:
        host = urlsplit(url).hostname or ""
        if host not in HOSTS_LOCAIS and os.environ.get("KG_EMBEDDINGS_REMOTO") != "1":
            return ("recusado", url, modelo or "")
        return ("url", url, modelo or "padrao")
    return None


def _caminho_cache(dir_dados, modelo):
    nome = re.sub(r"[^a-z0-9._-]", "_", (modelo or "padrao").lower()) or "padrao"
    return Path(dir_dados) / ".semantica" / f"{nome}.jsonl"


def _ler_cache(caminho):
    mapa = {}
    if caminho.is_file():
        for linha in caminho.read_text(encoding="utf-8").splitlines():
            try:
                e = json.loads(linha)
                mapa[e["hash"]] = e["vetor"]
            except (ValueError, KeyError, TypeError):
                continue  # linha corrompida: o texto volta ao provedor
    return mapa


def _gravar_cache(caminho, mapa):
    caminho.parent.mkdir(parents=True, exist_ok=True)
    caminho.write_text("".join(json.dumps({"hash": h, "vetor": v}, ensure_ascii=False) + "\n" for h, v in mapa.items()),
                       encoding="utf-8")


def _vetores_provedor(tipo, valor, modelo, textos):
    """Vetores do provedor para `textos`; exceções sobem para quem avisa e segue sem embeddings."""
    if tipo == "cmd":
        entrada = json.dumps({"modelo": modelo, "textos": textos}, ensure_ascii=False)
        r = subprocess.run(shlex.split(valor), input=entrada.encode("utf-8"), capture_output=True, timeout=TIMEOUT)
        vetores = json.loads(r.stdout.decode("utf-8"))["vetores"]
    else:
        corpo = json.dumps({"model": modelo, "input": textos}, ensure_ascii=False).encode("utf-8")
        req = Request(valor, data=corpo, headers={"Content-Type": "application/json"}, method="POST")
        with urlopen(req, timeout=TIMEOUT) as resp:  # noqa: S310 — URL vem do ambiente, validada por _provedor
            dados = json.loads(resp.read().decode("utf-8"))
            vetores = [d["embedding"] for d in dados["data"]]
    if len(vetores) != len(textos):
        raise ErroKG(f"provedor devolveu {len(vetores)} vetores para {len(textos)} textos")
    return [[float(x) for x in v] for v in vetores]


def _chamar(textos, avisos):
    """{hash: vetor} para os textos pedidos; {} quando não há provedor ou ele falhou (com aviso)."""
    prov = _provedor()
    if prov is None:
        return {}
    tipo, valor, modelo = prov
    if tipo == "recusado":
        avisos.append("provedorIndisponivel: endpoint externo sem consentimento; nada foi enviado. "
                      "Defina KG_EMBEDDINGS_REMOTO=1 para permitir enviar conteúdo do kg para fora.")
        return {}
    hashes = [hashlib.sha256(t.encode("utf-8")).hexdigest() for t in textos]
    try:
        vetores = _vetores_provedor(tipo, valor, modelo, textos)
    except Exception as e:  # noqa: BLE001 — a busca segue com as associações
        avisos.append(f"provedorIndisponivel: {type(e).__name__} em {TIMEOUT}s; seguindo só com as associações")
        return {}
    return dict(zip(hashes, vetores))


def _cosseno(a, b):
    na = math.sqrt(sum(x * x for x in a))
    nb = math.sqrt(sum(x * x for x in b))
    if na == 0 or nb == 0:
        return 0.0
    return sum(x * y for x, y in zip(a, b)) / (na * nb)


def similares(cp, consulta, avisos, dir_dados=None):
    """{id do documento: cosseno com a consulta} quando há provedor; sem provedor ou sem resposta, {}.

    Só os textos sem cache vão ao provedor (spec); a consulta é um texto como outro qualquer."""
    if _provedor() is None:
        return {}
    if dir_dados is None:
        from .armazenamento import dir_conhecimento
        dir_dados = dir_conhecimento()
    prov = _provedor()
    caminho = _caminho_cache(dir_dados, prov[2])
    cache = _ler_cache(caminho)
    textos, hashes = {}, {}
    for d in cp["docs"]:
        texto = " ".join(t for t in d["textos"].values() if t)
        h = hashlib.sha256(texto.encode("utf-8")).hexdigest()
        hashes[d["id"]] = h
        if h not in cache:
            textos[d["id"]] = texto
    consulta_h = hashlib.sha256(consulta.encode("utf-8")).hexdigest()
    if consulta_h not in cache:
        textos["$consulta"] = consulta
    if textos:
        novos = _chamar(list(textos.values()), avisos)
        if not novos:
            return {}
        cache.update(novos)
        _gravar_cache(caminho, cache)
    qv = cache.get(consulta_h)
    if not qv:
        return {}
    return {d["id"]: round(_cosseno(qv, cache[hashes[d["id"]]]), 4)
            for d in cp["docs"] if cache.get(hashes[d["id"]])}


def aquecer(grafo, canvases=None, dir_dados=None):
    """Pré-calcula os vetores de todos os documentos (cache), para a primeira busca não pagar a latência."""
    from . import busca

    avisos = []
    prov = _provedor()
    if prov is None:
        return {"vetores": 0, "avisos": ["nenhum provedor configurado (KG_EMBEDDINGS_CMD ou KG_EMBEDDINGS_URL); "
                                         "só as associações embutidas estarão disponíveis"]}
    cp = busca.corpus(grafo, canvases)
    textos = {d["id"]: " ".join(t for t in d["textos"].values() if t) for d in cp["docs"]}
    obtidos = _chamar(list(textos.values()), avisos)
    if dir_dados is None:
        from .armazenamento import dir_conhecimento
        dir_dados = dir_conhecimento()
    caminho = _caminho_cache(dir_dados, prov[2])
    _gravar_cache(caminho, {**_ler_cache(caminho), **obtidos})
    return {"vetores": len(obtidos), "modelo": prov[2], "avisos": avisos}


def situacao(dir_dados=None):
    """Estado para `kg doutor`: camada ativa, provedor e cache."""
    if dir_dados is None:
        from .armazenamento import dir_conhecimento
        dir_dados = dir_conhecimento()
    prov = _provedor()
    if prov is None:
        return {"camada": "associacoes (embutida)", "provedor": None, "cache": 0}
    tipo, valor, modelo = prov
    caminho = _caminho_cache(dir_dados, modelo)
    return {"camada": "associacoes + embeddings", "provedor": f"{tipo}: {valor}",
            "recusado": tipo == "recusado", "cache": len(_ler_cache(caminho))}
