"""Arquivos normativos por projeto. Quem chama segura a transação ou a trava de leitura (`kglib.arquivos`).

    data/<projeto>/specs/<capacidade>.toon            especificação vigente
    data/<projeto>/specs/.historico/<cap>/<rev>.toon  instantâneo de cada revisão da spec
    data/<projeto>/changes/<id>/change.toon           contrato da revisão atual
    data/<projeto>/changes/<id>/canvas.json           apresentação publicada
    data/<projeto>/changes/<id>/estado.json           execução (progresso, aprovação, evidências, auditoria)
    data/<projeto>/changes/<id>/manifesto.json        revisões e hashes do par
    data/<projeto>/changes/<id>/historico/<rev>/      change.toon e canvas.json de cada revisão
    data/<projeto>/normativo/                         conflitos, rastreabilidade, drift e autoridade
"""

import json

from . import ErroNorma, modelo
from .. import armazenamento, toon


def base(raiz):
    return armazenamento.dir_conhecimento(raiz)


def dumps(dados):
    return json.dumps(dados, ensure_ascii=False, indent=2, sort_keys=True) + "\n"


def _ler_json(caminho, padrao=None):
    if not caminho.is_file():
        return padrao
    try:
        return json.loads(caminho.read_text(encoding="utf-8"))
    except json.JSONDecodeError as e:
        raise ErroNorma("DADO_CORROMPIDO", f"{caminho.name} não é JSON válido: {e}", str(caminho),
                        "Restaure o arquivo pelo git")


def _ler_toon(caminho):
    try:
        return toon.decodificar(caminho.read_text(encoding="utf-8"))
    except toon.ErroTOON as e:
        raise ErroNorma("DADO_CORROMPIDO", f"{caminho.name} inválido: {e.mensagem}", f"{caminho} {e.caminho}",
                        "Restaure o arquivo pelo git")


# ------------------------------------------------------------------ specs

def caminho_spec(cap):
    return f"specs/{modelo.conferir_capacidade(cap)}.toon"


def capacidades(b):
    d = b / "specs"
    if not d.is_dir():
        return []
    return sorted(p.relative_to(d).as_posix()[:-5] for p in d.rglob("*.toon") if ".historico" not in p.parts)


def ler_spec(b, cap):
    caminho = b / caminho_spec(cap)
    return _ler_toon(caminho) if caminho.is_file() else None


def ler_specs(b):
    return {cap: ler_spec(b, cap) for cap in capacidades(b)}


def gravar_spec(lote, spec):
    texto = toon.codificar(spec)
    lote.escrever(caminho_spec(spec["capacidade"]), texto)
    lote.escrever(f"specs/.historico/{spec['capacidade']}/{spec['revisao']}.toon", texto)


# ------------------------------------------------------------------ changes

def conferir_id(cid):
    if not isinstance(cid, str) or not modelo.ID_CHANGE.match(cid) or len(cid) > 80:
        raise ErroNorma("CHANGE_ID_INVALIDO", f"id de Change inválido: {cid!r}", "id", "Use kebab-case, até 80")
    return cid


def pasta(cid):
    return f"changes/{conferir_id(cid)}"


def ids(b):
    d = b / "changes"
    if not d.is_dir():
        return []
    return sorted(p.name for p in d.iterdir() if (p / "change.toon").is_file() and modelo.ID_CHANGE.match(p.name))


def existe(b, cid):
    return (b / pasta(cid) / "change.toon").is_file()


def ler_change(b, cid):
    p = b / pasta(cid)
    if not (p / "change.toon").is_file():
        raise ErroNorma("CHANGE_NAO_ENCONTRADA", f"Change não encontrada: {cid}", "id",
                        "Liste com 'kg change listar'")
    return {"contrato": _ler_toon(p / "change.toon"), "estado": _ler_json(p / "estado.json"),
            "canvas": _ler_json(p / "canvas.json"), "manifesto": _ler_json(p / "manifesto.json")}


def ler_revisao(b, cid, revisao):
    p = b / pasta(cid) / "historico" / str(int(revisao))
    if not (p / "change.toon").is_file():
        raise ErroNorma("REVISAO_INEXISTENTE", f"revisão {revisao} de {cid} não existe", "revisao")
    return {"contrato": _ler_toon(p / "change.toon"), "canvas": _ler_json(p / "canvas.json")}


def gravar_change(lote, c, contrato_mudou=False):
    """Grava o que mudou da Change `c` ({contrato, estado, canvas, manifesto}) no lote."""
    cid = c["contrato"]["id"]
    p = pasta(cid)
    estado, manifesto = c["estado"], c["manifesto"]
    texto = modelo.serializar_contrato(c["contrato"])
    rev = estado["revisao"]
    entrada = next((r for r in manifesto["revisoes"] if r["revisao"] == rev), None)
    if contrato_mudou:
        lote.escrever(f"{p}/change.toon", texto)
        lote.escrever(f"{p}/historico/{rev}/change.toon", texto)
    manifesto["revisao"], manifesto["hash"] = rev, estado["hash"]
    if c.get("canvas") is not None:
        canvas = dumps(c["canvas"])
        info = {"revisao": c["canvas"]["mudanca"]["revisao"], "hash": c["canvas"]["mudanca"]["hash"],
                "conteudo": modelo.sha(canvas)}
        if manifesto.get("canvas") != info:
            lote.escrever(f"{p}/canvas.json", canvas)
            if info["revisao"] == rev:
                lote.escrever(f"{p}/historico/{rev}/canvas.json", canvas)
                if entrada:
                    entrada["canvas"] = info["conteudo"]
        manifesto["canvas"] = info
    lote.escrever(f"{p}/manifesto.json", dumps(manifesto))
    lote.escrever(f"{p}/estado.json", dumps(estado))


# ------------------------------------------------------------------ registros do projeto

def ler_registro(b, nome, padrao):
    return _ler_json(b / "normativo" / f"{nome}.json", padrao)


def gravar_registro(lote, nome, dados):
    lote.escrever(f"normativo/{nome}.json", dumps(dados))
