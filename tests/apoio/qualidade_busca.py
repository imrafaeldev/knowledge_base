#!/usr/bin/env python3
"""Calibração da busca sobre dados reais (não é teste automático: os dados mudam).

Uso: python3 tests/apoio/qualidade_busca.py [projeto] [consulta ...]
Mostra o top 5 de cada consulta e confere os critérios da change busca-unificada (design D10, tarefa 8.1).

Modo --contexto: python3 tests/apoio/qualidade_busca.py --contexto [projeto] [consulta ...] [--orcamento N] [--arquivo A]
Imprime o briefing (kg contexto) de cada consulta, com tamanho em tokens estimados e em caracteres, para calibrar os
pesos de kglib/contexto.py (change briefing-contexto-agente, tarefa 2.2).
"""

import glob
import json
from pathlib import Path
import sys
import time

RAIZ = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(RAIZ / "scripts"))
from kglib import busca, contexto  # noqa: E402

PADRAO = ["wallet", "wallets", "walet", "carteira", "notificacao email", "saldo", "teste benchmark"]
CRITERIOS = {
    "wallet": lambda r: r["resultados"][:1] and r["resultados"][0]["id"] == "servico:enginex-wallet",
    "wallets": lambda r: r["resultados"][:1] and r["resultados"][0]["id"] == "servico:enginex-wallet",
    "walet": lambda r: r["resultados"][:1] and r["resultados"][0]["id"] == "servico:enginex-wallet",
    "notificacao email": lambda r: r["total"] > 0,
}


PADRAO_CONTEXTO = ["saque na wallet", "pool de domínios por tenant", "moeda do operador nas telas de pagamento"]


def inspecionar_contexto(projeto, args, grafo, schema, canvases):
    orcamento, arquivos, consultas = None, [], []
    it = iter(args)
    for a in it:
        if a == "--orcamento":
            orcamento = int(next(it))
        elif a == "--arquivo":
            arquivos.append(next(it))
        else:
            consultas.append(a)
    for q in consultas or ([] if arquivos else PADRAO_CONTEXTO):
        inicio = time.perf_counter()
        p = contexto.montar(grafo, canvases=canvases, sinonimos=schema.get("sinonimos"), consulta=q, arquivos=arquivos,
                            orcamento=orcamento, tipos_validos=schema.get("tiposRelacao"))
        ms = (time.perf_counter() - inicio) * 1000
        texto = contexto.formatar_texto(p)
        extraidos = sum(1 for n in p["nos"] if n.get("extraido"))
        print(f"== {q!r}: {p['tokensEstimados']} tokens (orçamento {p['orcamento']}), JSON {len(json.dumps(p, ensure_ascii=False))} "
              f"car., texto {len(texto)} car., {ms:.0f} ms")
        print(f"   nós {len(p['nos'])} (extraídos {extraidos}), relações {len(p['relacoes'])}, seções {len(p['secoes'])}, "
              f"atenção {len(p['atencao'])}, omitidos {len(p['omitidos'])}, lacunas {p['lacunas']}")
        print(texto)
        print()
    return 0


def main():
    args = sys.argv[1:]
    modo_contexto = "--contexto" in args
    if modo_contexto:
        args.remove("--contexto")
    projeto = args.pop(0) if args and (RAIZ / "data" / args[0]).is_dir() else "enginex"
    consultas = args or PADRAO
    d = RAIZ / "data" / projeto
    grafo = json.loads((d / "graph.json").read_text(encoding="utf-8"))
    schema = json.loads((d / "schema.json").read_text(encoding="utf-8"))
    canvases = [busca.textos_canvas(json.loads(Path(f).read_text(encoding="utf-8")))
                for f in sorted(glob.glob(str(d / "canvas" / "*.json")))]
    if modo_contexto:
        return inspecionar_contexto(projeto, args, grafo, schema, canvases)
    modo = None
    if "--modo" in args:
        modo = args[args.index("--modo") + 1]
        args = [a for i, a in enumerate(args) if i not in (args.index("--modo"), args.index("--modo") + 1)]
        consultas = [a for a in args] or consultas
    falhas = []
    for q in consultas:
        inicio = time.perf_counter()
        r = busca.buscar_tudo(grafo, q, canvases=canvases, sinonimos=schema.get("sinonimos"), limite=5, modo=modo)
        ms = (time.perf_counter() - inicio) * 1000
        extra = f" modo={modo}" if modo else ""
        if r.get("avisos"):
            extra += "  avisos: " + "; ".join(r["avisos"])
        if r["parcial"]:
            extra += (f" parcial, faltando {', '.join(r['termosAusentes'])}" if r["termosAusentes"]
                      else " parcial (nenhum resultado tem todos os termos juntos)")
        print(f"== {q!r}: {r['total']} resultados em {ms:.0f} ms{extra}")
        for x in r["resultados"]:
            sem = f"  ({x['motivo']}, sim {x['similaridade']}" + (
                f", {','.join(x['termosAssociados'])})" if x.get("termosAssociados") else ")") if x.get("motivo") else ""
            print(f"   {x['pontuacao']:8.4f} [{x['natureza']}] {x['id']}{sem}")
            print(f"            {x['trecho'][:110]}")
        criterio = CRITERIOS.get(q) if projeto == "enginex" else None
        if criterio and not criterio(r):
            falhas.append(q)
    if falhas:
        print("\nCRITÉRIOS NÃO ATENDIDOS:", ", ".join(falhas))
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
