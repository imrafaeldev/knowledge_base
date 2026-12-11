"""Oráculo do teste diferencial da DSL: lê casos (JSONL) em stdin e imprime, para cada um, o que o Python decide.

Uso: PYTHONPATH=scripts python3 dsl_oracle.py < casos.jsonl
"""
import json
import sys

from kglib import canvas_dsl as d
from kglib.canvas_dsl import ErroDSL


def dec(v):
    if isinstance(v, dict):
        if set(v) == {"__set__"}:
            return set(v["__set__"])
        return {k: dec(x) for k, x in v.items()}
    if isinstance(v, list):
        return [dec(x) for x in v]
    return v


for linha in sys.stdin:
    if not linha.strip():
        continue
    caso = json.loads(linha)
    opts = dec(caso.get("opts") or {})
    try:
        avisos = d.validar_documento(caso["doc"], **opts)
        saida = {"ok": True, "avisos": avisos}
    except ErroDSL as e:
        saida = {"ok": False, "erro": e.como_dict()}
    print(json.dumps(saida, ensure_ascii=False))
