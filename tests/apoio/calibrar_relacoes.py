#!/usr/bin/env python3
"""Calibração do sugeridor de tipo de relação sobre dados reais (não é teste automático: os dados mudam).

Uso: python3 tests/apoio/calibrar_relacoes.py [projeto] [--amostra N]
Mostra a distribuição de confiança das arestas `relacionado-a` e uma amostra determinística das acima do limiar,
para conferir a olho se a sugestão faz sentido (meta da change sugerir-tipo-relacao: >= 60% de acertos em 30).
"""

from collections import Counter
import json
from pathlib import Path
import sys

RAIZ = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(RAIZ / "scripts"))
from kglib import relacoes  # noqa: E402


def main():
    args = sys.argv[1:]
    n = 30
    if "--amostra" in args:
        i = args.index("--amostra")
        n = int(args[i + 1])
        del args[i:i + 2]
    projeto = args[0] if args else "enginex"
    grafo = json.loads((RAIZ / "data" / projeto / "graph.json").read_text(encoding="utf-8"))
    schema = json.loads((RAIZ / "data" / projeto / "schema.json").read_text(encoding="utf-8"))
    ctx = relacoes.contexto(grafo)
    genericas = [a for a in grafo["arestas"] if a["tipo"] == relacoes.GENERICO and a["ciclo"]["status"] != "obsoleto"]
    faixas, fortes = Counter(), []
    for a in genericas:
        s = relacoes.sugerir(grafo, a["origem"], a["destino"], a["descricao"], schema["tiposRelacao"], ctx, ignorar=a)
        c = s[0]["confianca"] if s else 0.0
        faixas[f"{int(c * 10) / 10:.1f}"] += 1
        if relacoes.forte(s):
            fortes.append((a, s[0]))
    print(f"{len(genericas)} arestas '{relacoes.GENERICO}' ativas de {len(grafo['arestas'])}; "
          f"{len(fortes)} com sugestão >= {relacoes.LIMIAR}")
    print("distribuição da melhor confiança:", dict(sorted(faixas.items())))
    print("tipos sugeridos:", dict(Counter(s["tipo"] for _, s in fortes)))
    passo = max(1, len(fortes) // n)
    for a, s in fortes[::passo][:n]:
        inv = " [inverter]" if s.get("inverter") else ""
        print(f"- {a['origem']} -> {a['destino']}: {s['tipo']} {s['confianca']}{inv}\n    {a['descricao'][:160]}")


if __name__ == "__main__":
    main()
