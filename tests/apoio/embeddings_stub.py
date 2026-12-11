#!/usr/bin/env python3
"""Provedor de embeddings de teste (change busca-hibrida-semantica, tarefa 2.1).

Contrato do kg (design D3): stdin {"modelo": ..., "textos": [...]}, stdout {"vetores": [[...], ...]}.
O vetor é determinístico e feito sob medida para o fixture do test_kg_semantica: o eixo 0 liga a linguagem
da pergunta ("desfeito", "falha") à do registro ("estorno", "recusa"), para provar recuperação por significado.
Toda chamada conta em $KG_STUB_CONTAGEM para o teste saber quantos textos foram pedidos.
"""

import json
import os
from pathlib import Path
import re
import sys


def vetor(texto):
    eixos = [
        r"estorn|recus|desfe|desfaz|rever",  # desfazer um saque: pergunta e registro no mesmo eixo
        r"pagament|psp|falha|falhou",
        r"saque|retirada|withdraw",
    ]
    return [1.0 if re.search(p, texto, re.I) else 0.0 for p in eixos]


def main():
    pedido = json.load(sys.stdin)
    vetores = [vetor(t) for t in pedido["textos"]]
    contagem = os.environ.get("KG_STUB_CONTAGEM")
    if contagem:
        with Path(contagem).open("a", encoding="utf-8") as f:
            f.write(json.dumps(pedido["textos"]) + "\n")
    print(json.dumps({"vetores": vetores}))


if __name__ == "__main__":
    main()
