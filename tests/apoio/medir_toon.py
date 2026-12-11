#!/usr/bin/env python3
"""Mede o tamanho de contratos e specs em TOON contra JSON, sem chamadas remotas.

Uso: python3 tests/apoio/medir_toon.py [pasta-openspec]
Importa uma cópia do OpenSpec (padrão: a do repositório) num projeto temporário e compara bytes e tokens estimados
(caracteres/4, a mesma estimativa de `kg contexto`; não é um tokenizador real, então não prova economia em modelo algum).
"""

import json
import os
from pathlib import Path
import shutil
import sys
import tempfile

RAIZ = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(RAIZ / "scripts"))

from kglib import toon  # noqa: E402
from kglib.normas import importacao, mudancas, repo  # noqa: E402


def medir(valores):
    totais = {"toon": 0, "json compacto": 0, "json indentado": 0}
    for v in valores:
        totais["toon"] += len(toon.codificar(v))
        totais["json compacto"] += len(json.dumps(v, ensure_ascii=False, separators=(",", ":")))
        totais["json indentado"] += len(json.dumps(v, ensure_ascii=False, indent=2))
    return totais


def main():
    origem = Path(sys.argv[1]) if len(sys.argv) > 1 else RAIZ / "openspec"
    tmp = Path(tempfile.mkdtemp(prefix="kg-toon-"))
    try:
        dados = tmp / "data" / "medida"
        dados.mkdir(parents=True)
        shutil.copy(RAIZ / "knowledge" / "schema.json", dados / "schema.json")
        os.environ.update(KG_REPO=str(tmp), KG_RAIZ=str(tmp), KG_PROJETO="medida")
        importacao.aplicar(tmp, origem, por="medir")
        b = repo.base(tmp)
        grupos = {"contratos de Change": [c["contrato"] for c in mudancas.carregar_todas(b)],
                  "specs vigentes": list(repo.ler_specs(b).values())}
        for nome, valores in grupos.items():
            totais = medir(valores)
            print(f"{nome} ({len(valores)} documentos)")
            for formato, n in totais.items():
                print(f"  {formato:<15} {n:>9} caracteres  ~{n // 4:>7} tokens  "
                      f"{100 * n / totais['json compacto']:6.1f}% do JSON compacto")
    finally:
        shutil.rmtree(tmp)


if __name__ == "__main__":
    main()
