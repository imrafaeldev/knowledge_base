"""Diff estrutural entre revisões de um canvas (spec conhecimento-canvas/armazenamento, "Diff estrutural").

Seções e blocos casados por `id` — a DSL já exige ids únicos, então o diff é determinístico. Dentro de um bloco
alterado, os campos que mudaram e, nos textos, as palavras inseridas e removidas (`difflib.SequenceMatcher`). O
servidor usa este módulo em `/canvas/<id>/diff.json`; o leitor só exibe. Nada aqui grava.
"""

from difflib import SequenceMatcher

from .canvas_dsl import CAMPOS_SISTEMA, ErroDSL

# carimbos de revisão e campos que o diff de topo não deve apontar (o resumo usa só o conteúdo)
_SEM_DIFF = (*CAMPOS_SISTEMA, "id", "impressoes")


class ErroConflitoComDiff(ErroDSL):
    """`CANVAS_REVISAO_CONFLITANTE` com o resumo do diff e os autores intermediários (spec "conflito com diff")."""

    def __init__(self, mensagem, resumo, autores):
        super().__init__("CANVAS_REVISAO_CONFLITANTE", mensagem, "revisao",
                         "Releia o canvas (canvas_obter), veja o diff (canvas_diff), reaplique sua mudança sobre a "
                         "versão atual e envie a revisão atual")
        self.resumo, self.autores = resumo, autores

    def como_dict(self):
        return dict(super().como_dict(), resumo=self.resumo, autores=self.autores)


def _corpo(doc):
    return {k: v for k, v in doc.items() if k not in _SEM_DIFF}


def _campo_texto(valor):
    """Qualquer texto não vazio ganha diff de palavras (marca o que mudou mesmo em rótulos curtos)."""
    return isinstance(valor, str) and bool(valor.strip())


def _palavras(de, para):
    """Palavras inseridas (+) e removidas (-) entre dois textos, na ordem em que aparecem."""
    a, b = de.split(), para.split()
    saida = []
    for op, i1, i2, j1, j2 in SequenceMatcher(a=a, b=b, autojunk=False).get_opcodes():
        if op in ("delete", "replace") and a[i1:i2]:
            saida.append({"op": "-", "texto": " ".join(a[i1:i2])})
        if op in ("insert", "replace") and b[j1:j2]:
            saida.append({"op": "+", "texto": " ".join(b[j1:j2])})
    return saida


def _item(alterado, novo, id_de="id", sem=()):
    """Diff de um bloco/seção (casados por id): estado, posição e campos que mudaram.

    `sem` exclui campos do diff de campos (a seção exclui 'blocos': o detalhe de cada bloco já está em item.blocos).
    """
    if novo is None:
        return {"id": alterado.get(id_de), "estado": "removido"}
    if alterado is None:
        return {"id": novo.get(id_de), "estado": "adicionado"}
    item = {"id": novo.get(id_de), "estado": "igual"}
    if alterado != novo:
        item["estado"] = "alterado"
        campos = []
        for k in sorted(set(alterado) | set(novo)):
            if k == id_de or k in sem or alterado.get(k) == novo.get(k):
                continue
            campo = {"campo": k, "de": alterado.get(k), "para": novo.get(k)}
            if _campo_texto(alterado.get(k)) and _campo_texto(novo.get(k)):
                campo["palavras"] = _palavras(alterado[k], novo[k])
            campos.append(campo)
        item["campos"] = campos
    return item


def _blocos(de, para):
    antes = {b.get("id"): b for b in (de or []) if isinstance(b, dict) and "id" in b}
    agora = {b.get("id"): b for b in (para or []) if isinstance(b, dict) and "id" in b}
    saida = []
    for bid in [b.get("id") for b in (para or []) if isinstance(b, dict)] + \
             [b.get("id") for b in (de or []) if isinstance(b, dict) and b.get("id") not in agora]:
        if bid is None or any(x["id"] == bid for x in saida):
            continue
        item = _item(antes.get(bid), agora.get(bid))
        item["tipo"] = (agora.get(bid) or antes.get(bid) or {}).get("tipo")
        ordem_de = [i for i, b in enumerate(de or []) if isinstance(b, dict) and b.get("id") == bid]
        ordem_para = [i for i, b in enumerate(para or []) if isinstance(b, dict) and b.get("id") == bid]
        if ordem_de and ordem_para and ordem_de != ordem_para:
            item["movido"] = {"de": ordem_de[0] + 1, "para": ordem_para[0] + 1}
        saida.append(item)
    return saida


def _secoes(de, para):
    antes = {s.get("id"): (i, s) for i, s in enumerate(de or []) if isinstance(s, dict) and "id" in s}
    agora = {s.get("id"): (i, s) for i, s in enumerate(para or []) if isinstance(s, dict) and "id" in s}
    saida = []
    for sid in [s.get("id") for s in (para or []) if isinstance(s, dict)] + \
             [s.get("id") for s in (de or []) if isinstance(s, dict) and s.get("id") not in agora]:
        if sid is None or any(x["id"] == sid for x in saida):
            continue
        a, n = antes.get(sid), agora.get(sid)
        item = _item(a and a[1], n and n[1], sem=("blocos",))
        if a and n and a[0] != n[0] and item["estado"] == "igual":
            item["movida"] = {"de": a[0] + 1, "para": n[0] + 1}
        if item["estado"] != "removido" and n:
            item["titulo"] = n[1].get("titulo")
        if a and n:
            item["blocos"] = _blocos(a[1].get("blocos"), n[1].get("blocos"))
        elif n:
            item["blocos"] = _blocos([], n[1].get("blocos"))
        elif a:
            item["blocos"] = _blocos(a[1].get("blocos"), [])
            item["titulo"] = a[1].get("titulo")
        saida.append(item)
    return saida


def comparar(de, para):
    """Diff completo entre dois documentos de canvas (com carimbos; só o conteúdo entra no diff)."""
    a, b = _corpo(de), _corpo(para)
    topo = []
    for k in sorted(set(a) | set(b)):
        if k in ("secoes", "blocos") or a.get(k) == b.get(k):
            continue
        campo = {"campo": k, "de": a.get(k), "para": b.get(k)}
        if _campo_texto(a.get(k)) and _campo_texto(b.get(k)):
            campo["palavras"] = _palavras(a[k], b[k])
        topo.append(campo)
    diff = {"de": {"revisao": de.get("revisao"), "em": de.get("atualizadoEm"), "por": de.get("atualizadoPor")},
            "para": {"revisao": para.get("revisao"), "em": para.get("atualizadoEm"), "por": para.get("atualizadoPor")},
            "topo": topo,
            "blocos": _blocos(a.get("blocos"), b.get("blocos")),
            "secoes": _secoes(a.get("secoes"), b.get("secoes"))}
    diff["resumo"] = resumo(diff)
    return diff


def resumo(diff):
    """O diff em uma linha por mudança (para o erro de conflito e a resposta compacta)."""
    linhas = [f"{t['campo']}: {t['para'] if t['para'] is not None else '(removido)'}" for t in diff.get("topo", [])]
    for item in diff.get("blocos", []) + [b for s in diff.get("secoes", []) for b in s.get("blocos", [])]:
        linhas.append(_linha_item(item, "bloco"))
    for s in diff.get("secoes", []):
        prefixo = _linha_item(s, "seção")
        if prefixo:
            linhas.append(prefixo)
        elif s.get("movida"):
            linhas.append(f"seção {s['id']} movida para a posição {s['movida']['para']}")
    return [x for x in linhas if x]


def _linha_item(item, rotulo):
    if item["estado"] == "igual":
        return f"{rotulo} {item['id']} movido para a posição {item['movido']['para']}" if item.get("movido") else ""
    if item["estado"] == "adicionado":
        return f"{rotulo} {item['id']} adicionado"
    if item["estado"] == "removido":
        return f"{rotulo} {item['id']} removido"
    campos = ", ".join(c["campo"] for c in item.get("campos", []))
    return f"{rotulo} {item['id']} alterado ({campos})" + (" e movido" if item.get("movido") else "")


def autores_intermediarios(doc, revisao_pedida):
    """Autores das revisões entre a que o agente tinha e a atual (para o conflito explicar quem mexeu)."""
    return [{"revisao": h["revisao"], "por": h.get("por"), "em": h.get("em"), "nota": h.get("nota")}
            for h in doc.get("historico", []) if revisao_pedida < h.get("revisao", 0)]
