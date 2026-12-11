#!/usr/bin/env python3
"""Validação cruzada da inferência de domínio sobre dados reais (não é teste automático: os dados mudam).

Uso: python3 tests/apoio/validar_dominios.py [projeto|caminho-da-pasta-de-dados] [--cenario completo|criacao|repo]
                                             [--amostra N] [--erros]

Para cada nó que já tem domínio, a inferência roda como se o domínio estivesse escondido (ela nunca lê o domínio do
próprio nó; os vizinhos e os nós da tarefa mantêm os seus) e o resultado é comparado ao domínio real. Três cenários,
sempre resumidos no começo:
- completo: todos os sinais (o que `ligar`, `mostrar` e o lote veem);
- criacao: sem o sinal de vizinhos (o nó recém-criado ainda não tem arestas);
- repo: só o repositório (o quanto o mapa `dominios[].repos` acerta sozinho).
Cada linha traz quantos nós a inferência aplicaria (limiares 0.6 e 0.2), a cobertura e o acerto entre os aplicados
(meta da change inferir-dominio-no: >= 85% no completo e na criação). `--cenario` escolhe o cenário detalhado (padrão
completo): acerto por sinal e, com `--erros`, cada erro. Também conta os nós sem domínio hoje e quantos o lote classificaria.
"""

from collections import Counter
import json
from pathlib import Path
import sys

RAIZ = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(RAIZ / "scripts"))
from kglib import dominios  # noqa: E402

CENARIOS = {"completo": (), "criacao": ("vizinhos",), "repo": ("vizinhos", "tarefa", "texto")}


def carregar(alvo):
    pasta = Path(alvo) if Path(alvo).is_dir() else RAIZ / "data" / alvo
    grafo = json.loads((pasta / "graph.json").read_text(encoding="utf-8"))
    schema = json.loads((pasta / "schema.json").read_text(encoding="utf-8"))
    return grafo, schema


def validar(grafo, schema, sem_sinais=()):
    """[(nó, real, resultado)] da inferência com o domínio de cada nó classificado escondido."""
    ctx = dominios.Contexto(grafo, schema)
    saida = []
    for no in grafo["nos"]:
        if not no.get("dominio") or no.get("ciclo", {}).get("status") == "obsoleto":
            continue
        saida.append((no, no["dominio"], dominios.inferir(grafo, no, schema, ctx, sem_sinais=sem_sinais)))
    return saida


def resumo(resultados):
    """(aplicados, certos): nós em que a inferência passaria dos limiares e quantos deles têm o domínio real."""
    aplicados = [x for x in resultados if x[2]["dominio"]]
    return aplicados, [x for x in aplicados if x[2]["dominio"] == x[1]]


def main():
    args = sys.argv[1:]
    n, erros, cenario = 10, "--erros" in args, "completo"
    if erros:
        args.remove("--erros")
    for opcao in ("--amostra", "--cenario"):
        if opcao in args:
            i = args.index(opcao)
            valor = args[i + 1]
            del args[i:i + 2]
            if opcao == "--amostra":
                n = int(valor)
            else:
                cenario = valor
    if cenario not in CENARIOS:
        sys.exit(f"cenário desconhecido: {cenario}; use {', '.join(CENARIOS)}")
    grafo, schema = carregar(args[0] if args else "enginex")
    por_cenario = {nome: validar(grafo, schema, sem) for nome, sem in CENARIOS.items()}
    for nome, resultados in por_cenario.items():
        aplicados, certos = resumo(resultados)
        print(f"{nome:<8} {len(resultados)} nós com domínio; aplicaria em {len(aplicados)} "
              f"(cobertura {len(aplicados) / max(len(resultados), 1):.0%}); acertos {len(certos)} → "
              f"acerto {len(certos) / max(len(aplicados), 1):.1%}" + ("  (meta >= 85%)" if nome != "repo" else ""))
    resultados = por_cenario[cenario]
    aplicados, _ = resumo(resultados)
    por_sinal = Counter(), Counter()
    for _, real, r in aplicados:
        for s in r["sinais"]:
            por_sinal[0][s] += 1
            por_sinal[1][s] += r["dominio"] == real
    print(f"cenário {cenario}: acerto por sinal presente nos aplicados:",
          {s: f"{por_sinal[1][s]}/{por_sinal[0][s]}" for s in por_sinal[0]})
    conflitos = [x for x in resultados if x[2]["conflito"]]
    print(f"cenário {cenario}: {len(conflitos)} conflitos repositório x tarefa sem vitória clara (não aplicados)")
    if erros:
        for no, real, r in aplicados:
            if r["dominio"] != real:
                print(f"- ERRO {no['id']}: real {real}, inferido {r['dominio']} ({r['confianca']}): {r['motivo']}")
    sem = [no for no in grafo["nos"] if dominios.elegivel(no)]
    ctx = dominios.Contexto(grafo, schema)
    classificaveis = [(no, dominios.inferir(grafo, no, schema, ctx)) for no in sem]
    aplic = [(no, r) for no, r in classificaveis if r["dominio"]]
    print(f"{len(sem)} nós elegíveis sem domínio hoje; a inferência (uma passada) classificaria {len(aplic)}")
    passo = max(1, len(aplic) // n)
    for no, r in aplic[::passo][:n]:
        print(f"- {no['id']}: {r['dominio']} ({r['confianca']}) — {r['motivo']}\n    {no['titulo']}: {no['resumo'][:140]}")


if __name__ == "__main__":
    main()
