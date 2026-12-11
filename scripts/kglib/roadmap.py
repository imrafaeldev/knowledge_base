"""Dados da tela de roadmap: as Changes do projeto em raias por fase, com estado, dependências e prontidão.

Lê só as pastas das Changes (nunca o graph.json) e não escreve nada. "Pronta" segue a regra do gate de
`kg_change_iniciar`: estado ainda não iniciado e todas as dependências arquivadas.
"""

import re

from . import ciclo
from .normas import mudancas, repo
from . import arquivos

NAO_INICIADAS = ("rascunho", "proposta", "aprovada")
SEM_FASE = "sem-fase"


def _chave_fase(fid):
    """Ordem natural do id (F2 antes de F10)."""
    return [(0, int(p), "") if p.isdigit() else (1, 0, p.lower()) for p in re.findall(r"\d+|\D+", fid)]


def _progresso(c):
    tarefas = c["contrato"]["tarefas"]
    feitas = sum(c["estado"]["tarefas"].get(t["id"], {}).get("status") == "concluida" for t in tarefas)
    return {"total": len(tarefas), "concluidas": feitas}


def painel(dir_dados, incluir_canceladas=False):
    """{geradoEm, totais, fases: [{id, nome, changes: [...]}]}; a raia 'sem-fase' vem por último."""
    with arquivos.leitura(dir_dados):
        todas = mudancas.carregar_todas(dir_dados)
    estados = {c["contrato"]["id"]: c["estado"]["estado"] for c in todas}
    dependentes = {}
    for c in todas:
        for d in c["contrato"].get("dependencias", []):
            dependentes.setdefault(d, []).append(c["contrato"]["id"])
    raias, totais = {}, {"changes": 0, "prontas": 0, "porEstado": {}}
    for c in todas:
        contrato, estado = c["contrato"], c["estado"]
        if estado["estado"] == "cancelada" and not incluir_canceladas:
            continue
        cid = contrato["id"]
        deps = contrato.get("dependencias", [])
        ausentes = [d for d in deps if d not in estados]
        bloqueada_por = [d for d in deps if d in estados and estados[d] != "arquivada"]
        pronta = estado["estado"] in NAO_INICIADAS and not ausentes and not bloqueada_por
        fase = estado.get("fase")
        raia = raias.setdefault(fase["id"] if fase else SEM_FASE,
                                {"id": fase["id"] if fase else SEM_FASE, "nome": None, "changes": []})
        if fase and fase.get("nome") and not raia["nome"]:
            raia["nome"] = fase["nome"]
        raia["changes"].append({
            "id": cid, "titulo": contrato["titulo"], "estado": estado["estado"], "revisao": estado["revisao"],
            "dependencias": deps, "dependentes": sorted(dependentes.get(cid, [])), "pronta": pronta,
            "bloqueadaPor": bloqueada_por, "dependenciasAusentes": ausentes, "tarefas": _progresso(c),
            "atualizadoEm": estado.get("atualizadoEm")})
        totais["changes"] += 1
        totais["prontas"] += pronta
        totais["porEstado"][estado["estado"]] = totais["porEstado"].get(estado["estado"], 0) + 1
    if SEM_FASE in raias:
        raias[SEM_FASE]["nome"] = "Sem fase"
    ordem = sorted((k for k in raias if k != SEM_FASE), key=_chave_fase) + ([SEM_FASE] if SEM_FASE in raias else [])
    fases = []
    for k in ordem:
        raia = raias[k]
        raia["changes"].sort(key=lambda x: _chave_fase(x["id"]))
        fases.append(raia)
    return {"geradoEm": ciclo.formatar(ciclo.agora_dt()), "estados": list(mudancas.ESTADOS), "totais": totais,
            "fases": fases}
