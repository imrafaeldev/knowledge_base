"""Inferência da fase de planejamento das Changes existentes (Change roadmap-por-fase).

Só a menção explícita "(F<n> <nome>)" na motivação conta: "(F2 Operação universal)" vira {id: "F2", nome:
"Operação universal"}. Sem menção, ou com menções a fases diferentes, a Change fica sem fase; nada é adivinhado
(nem pelo prefixo do id). Simulação por padrão; aplicar não sobrescreve fase já definida.
"""

import re

from . import modelo, mudancas, repo
from .. import arquivos

MENCAO = re.compile(r"\((F\d+)\s+([^()\n]{1,120})\)")


def inferir_de(contrato):
    """(fase, motivo) a partir da motivação; fase None quando não há menção única."""
    achados = {}
    for fid, nome in MENCAO.findall(contrato.get("motivacao") or ""):
        achados.setdefault(fid, nome.strip())
    if not achados:
        return None, "a motivação não cita '(F<n> <nome>)'"
    if len(achados) > 1:
        return None, "a motivação cita mais de uma fase: " + ", ".join(achados)
    fid, nome = next(iter(achados.items()))
    return modelo.normalizar_fase({"id": fid, "nome": nome}), None


def inferir(raiz, aplicar=False, por=None, sessao=None):
    """{simulado, inferidas: [{id, fase}], mantidas: [{id, fase, inferida?}], semFase: [{id, motivo}]}."""
    b = repo.base(raiz)
    with arquivos.leitura(b):
        todas = mudancas.carregar_todas(b)
    inferidas, mantidas, sem_fase = [], [], []
    for c in todas:
        cid, atual = c["contrato"]["id"], c["estado"].get("fase")
        fase, motivo = inferir_de(c["contrato"])
        if atual:
            item = {"id": cid, "fase": atual}
            if fase and fase != atual:
                item["inferida"] = fase
            mantidas.append(item)
        elif fase:
            inferidas.append({"id": cid, "fase": fase})
        else:
            sem_fase.append({"id": cid, "motivo": motivo})
    if aplicar:
        for item in inferidas:
            mudancas.definir_fase(raiz, item["id"], item["fase"], por=por, sessao=sessao)
    return {"simulado": not aplicar, "inferidas": inferidas, "mantidas": mantidas, "semFase": sem_fase}
