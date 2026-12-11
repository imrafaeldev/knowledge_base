"""Telemetria local, agregada e opcional do uso do grafo."""

from datetime import date, timedelta
import fcntl
import json
import os
from pathlib import Path
import tempfile
import threading

from . import ErroKG
from . import armazenamento

_LOCK_SESSOES = threading.Lock()
_LIDOS = {}
_DIAS = 180


def _caminho(raiz):
    return armazenamento.dir_conhecimento(raiz) / ".uso" / "uso.json"


def _hoje():
    return date.today().isoformat()


def _ler(caminho):
    try:
        dados = json.loads(caminho.read_text(encoding="utf-8"))
        if not isinstance(dados, dict):
            dados = {}
        dias = {}
        dias_origem = dados.get("dias")
        for data, itens in (dias_origem.items() if isinstance(dias_origem, dict) else ()):
            if not isinstance(data, str) or not isinstance(itens, dict):
                continue
            dias[data] = {identificador: {k: v for k, v in contadores.items()
                                          if k in ("devolvido", "lido", "usado") and type(v) is int and v >= 0}
                          for identificador, contadores in itens.items()
                          if isinstance(identificador, str) and isinstance(contadores, dict)}
        lacunas = {}
        lacunas_origem = dados.get("lacunas")
        for data, termos in (lacunas_origem.items() if isinstance(lacunas_origem, dict) else ()):
            if isinstance(data, str) and isinstance(termos, dict):
                lacunas[data] = {t: n for t, n in termos.items()
                                 if isinstance(t, str) and type(n) is int and n >= 0}
        avaliacoes = dados.get("avaliacoes")
        sessoes = dados.get("sessoes")
        sessoes_ok = {}
        if isinstance(sessoes, dict):
            sessoes_ok = {s: {"em": v["em"], "lidos": sorted(set(i for i in v["lidos"] if isinstance(i, str)))}
                          for s, v in sessoes.items() if isinstance(s, str) and isinstance(v, dict)
                          and isinstance(v.get("em"), str) and isinstance(v.get("lidos"), list)}
        return {"dias": dias, "avaliacoes": [a for a in avaliacoes if isinstance(a, dict)]
                if isinstance(avaliacoes, list) else [], "lacunas": lacunas, "sessoes": sessoes_ok}
    except (OSError, ValueError):
        return {"dias": {}, "avaliacoes": [], "lacunas": {}, "sessoes": {}}


def _gravar(raiz, mutacao):
    caminho = _caminho(raiz)
    try:
        caminho.parent.mkdir(parents=True, exist_ok=True)
        with (caminho.parent / ".uso.lock").open("w") as trava:
            fcntl.flock(trava, fcntl.LOCK_EX)
            dados = _ler(caminho)
            hoje = date.fromisoformat(_hoje())
            minimo = (hoje - timedelta(days=_DIAS - 1)).isoformat()
            dados["dias"] = {d: v for d, v in dados["dias"].items() if d >= minimo}
            dados["lacunas"] = {d: v for d, v in dados["lacunas"].items() if d >= minimo}
            dados["sessoes"] = {s: v for s, v in dados["sessoes"].items() if v["em"] >= minimo}
            mutacao(dados)
            fd, temporario = tempfile.mkstemp(prefix=".uso-", suffix=".tmp", dir=caminho.parent)
            try:
                with os.fdopen(fd, "w", encoding="utf-8") as f:
                    json.dump(dados, f, ensure_ascii=False, separators=(",", ":"))
                    f.flush()
                    os.fsync(f.fileno())
                os.replace(temporario, caminho)
            finally:
                if os.path.exists(temporario):
                    os.unlink(temporario)
            fcntl.flock(trava, fcntl.LOCK_UN)
    except (OSError, ValueError, TypeError):
        return False
    return True


def registrar(raiz, evento, ids=(), sessao=None):
    if os.environ.get("KG_TELEMETRIA") == "0":
        return
    ids = set(i for i in ids if isinstance(i, str) and i)
    sessao = sessao or os.environ.get("KG_SESSAO")

    def alterar(dados):
        dia = dados["dias"].setdefault(_hoje(), {})
        for identificador in ids:
            contadores = dia.setdefault(identificador, {})
            contadores[evento] = contadores.get(evento, 0) + 1
        if evento == "lido" and sessao and ids:
            entrada = dados["sessoes"].setdefault(sessao, {"em": _hoje(), "lidos": []})
            entrada["em"] = _hoje()
            entrada["lidos"] = sorted(set(entrada["lidos"]) | ids)

    _gravar(raiz, alterar)
    if evento == "lido" and sessao:
        with _LOCK_SESSOES:
            _LIDOS.setdefault((str(_caminho(raiz)), sessao), set()).update(ids)


def registrar_lacunas(raiz, termos):
    if os.environ.get("KG_TELEMETRIA") == "0":
        return

    def alterar(dados):
        dia = dados["lacunas"].setdefault(_hoje(), {})
        for termo in set(t for t in termos if isinstance(t, str) and t):
            dia[termo] = dia.get(termo, 0) + 1

    _gravar(raiz, alterar)


def usados(raiz, ids, sessao):
    if not sessao or os.environ.get("KG_TELEMETRIA") == "0":
        return
    chave = (str(_caminho(raiz)), sessao)
    with _LOCK_SESSOES:
        lidos = _LIDOS.get(chave, set()) | set(carregar(raiz).get("sessoes", {}).get(sessao, {}).get("lidos", []))
        selecionados = set(ids) & lidos
    if selecionados:
        registrar(raiz, "usado", selecionados)


def avaliar(raiz, p):
    valor, motivo = p.get("avaliacao"), str(p.get("motivo") or "").strip()
    if valor not in ("util", "inutil", "enganoso"):
        raise ErroKG("avaliação deve ser util, inutil ou enganoso")
    if not isinstance(p.get("id"), str) or not p["id"].strip():
        raise ErroKG("id obrigatório")
    if not motivo or len(motivo) > 280:
        raise ErroKG("motivo obrigatório, com até 280 caracteres")
    registro = {"id": p["id"], "avaliacao": valor, "motivo": motivo,
                "em": _hoje(), "por": p.get("por"), "sessao": p.get("sessao")}
    if os.environ.get("KG_TELEMETRIA") == "0":
        return {"id": registro["id"], "registrada": False, "telemetriaDesligada": True}

    def alterar(dados):
        dados["avaliacoes"].append(registro)

    if not _gravar(raiz, alterar):
        raise ErroKG("não foi possível gravar a avaliação local")
    return {"id": registro["id"], "avaliacao": valor, "motivo": motivo,
            **({"orientacao": f"Confira a fonte e revalide com kg_revalidar (CLI: kg revalidar {p['id']} --resultado alterado)"}
               if valor == "enganoso" else {})}


def carregar(raiz):
    return _ler(_caminho(raiz))
