#!/usr/bin/env python3
"""Calibração do detector de quase duplicatas sobre dados reais (não é teste automático: os dados mudam).

Uso: python3 tests/apoio/calibrar_duplicatas.py [projeto] [--amostra N] [--minimo 0.6]
Lê data/<projeto>/graph.json do repositório do kg (ou de $KG_REPO, para rodar sobre uma cópia), mostra quantos pares
caem em cada faixa (recusa >= 0.85, leitura >= 0.75, aviso >= 0.6) e uma amostra determinística dos pares, para
conferir a olho se são de fato o mesmo fato (verdadeiro positivo) ou fatos distintos (falso positivo).
"""

from collections import Counter
import json
import os
from pathlib import Path
import sys

RAIZ = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(RAIZ / "scripts"))
from kglib import similaridade as sim  # noqa: E402


def main():
    args = sys.argv[1:]
    opcoes = {"--amostra": 10, "--minimo": sim.LIMIAR_AVISO}
    for chave, padrao in list(opcoes.items()):
        if chave in args:
            i = args.index(chave)
            opcoes[chave] = type(padrao)(args[i + 1])
            del args[i:i + 2]
    projeto = args[0] if args else "enginex"
    base = Path(os.environ.get("KG_REPO") or RAIZ)
    grafo = json.loads((base / "data" / projeto / "graph.json").read_text(encoding="utf-8"))
    pares = sim.pares(grafo, opcoes["--minimo"])
    faixas = Counter()
    for p in pares:
        s = p["similaridade"]
        faixas["recusa (>= %.2f)" % sim.LIMIAR_RECUSA if s >= sim.LIMIAR_RECUSA else
               "leitura (>= %.2f)" % sim.LIMIAR_LEITURA if s >= sim.LIMIAR_LEITURA else
               "aviso (>= %.2f)" % sim.LIMIAR_AVISO] += 1
    ativos = sum(1 for n in grafo["nos"] if n["ciclo"]["status"] != "obsoleto")
    print(f"{ativos} nós ativos; {len(pares)} pares >= {opcoes['--minimo']}")
    print("por faixa:", dict(sorted(faixas.items())))
    print("por tipos:", dict(Counter(f"{p['a']['tipo']}/{p['b']['tipo']}" for p in pares)))
    n = opcoes["--amostra"]
    passo = max(1, len(pares) // n) if n else 1
    for p in pares[::passo][:n]:
        print(f"- {p['similaridade']:.3f}  {p['a']['id']}  ~  {p['b']['id']}\n"
              f"      {p['a']['titulo']}\n      {p['b']['titulo']}")


if __name__ == "__main__":
    main()
