"""Gate da fase 0: o kg só assume a autoridade normativa com tudo verificado, E2E nos três harnesses e aprovação humana.

Nada é removido: o OpenSpec continua no repositório (e no git). O cutover grava quem aprovou e a reversão o desfaz.
"""

from pathlib import Path

from . import ErroNorma, conformidade, importacao, mudancas, repo
from .. import arquivos
from ..harness import HARNESSES, PAPEIS, config

PREDECESSORAS = ("kg-specifications-changes", "kg-dual-representation", "kg-harness-configuration",
                 "kg-impact-conformance", "kg-agent-orchestration")
MIGRACAO = "kg-openspec-migration"
FLUXOS = ("explore", "propose", "apply", "verify", "archive")
REQUISITOS_E2E = ("delegacao", "configuracao-independente", "toon-canvas", "impacto", "conflito", "conformidade")


def registrar_e2e(raiz, harness, item, resultado, evidencia, versao=None, por=None, sessao=None):
    """Guarda o resultado de um passo de aceitação executado num harness real."""
    if harness not in HARNESSES:
        raise ErroNorma("HARNESS_DESCONHECIDO", f"harness desconhecido: {harness!r}", "harness")
    if item not in FLUXOS + REQUISITOS_E2E:
        raise ErroNorma("E2E_INVALIDO", f"item desconhecido: {item!r}", "item",
                        "Use " + ", ".join(FLUXOS + REQUISITOS_E2E))
    if resultado not in ("ok", "falhou", "nao-executado"):
        raise ErroNorma("E2E_INVALIDO", "resultado deve ser ok, falhou ou nao-executado", "resultado")
    if not (evidencia or "").strip():
        raise ErroNorma("E2E_SEM_EVIDENCIA", "descreva a evidência (comando, saída ou arquivo)", "evidencia")
    pedido = mudancas.Pedido(raiz, por, sessao)
    with arquivos.transacao(pedido.base) as lote:
        dados = repo.ler_registro(pedido.base, "e2e", {})
        dados.setdefault(harness, {})[item] = {"resultado": resultado, "evidencia": evidencia.strip()[:4000],
                                               "versao": versao, "em": pedido.agora, "por": pedido.por}
        repo.gravar_registro(lote, "e2e", dados)
    return {"harness": harness, "item": item, "resultado": resultado}


def situacao(raiz, origem=None):
    """Cada gate da fase 0 com o motivo de não estar cumprido."""
    b = repo.base(raiz)
    origem = Path(origem) if origem else raiz / "openspec"
    gates = []

    def gate(nome, faltas):
        gates.append({"gate": nome, "ok": not faltas, "faltas": faltas})

    with arquivos.leitura(b):
        faltas = []
        for cid in PREDECESSORAS + (MIGRACAO,):
            if not repo.existe(b, cid):
                faltas.append(f"{cid}: não existe no kg")
                continue
            e = repo.ler_change(b, cid)["estado"]
            if e["estado"] not in ("verificada", "arquivada") or not e.get("verificacao"):
                faltas.append(f"{cid}: {e['estado']} sem verificação nativa por evidência")
        gate("changes-verificadas", faltas)
        e2e = repo.ler_registro(b, "e2e", {})
        autoridade = repo.ler_registro(b, "autoridade", None)
    for h in HARNESSES:
        faltas = [f"{x}: {(e2e.get(h, {}).get(x) or {}).get('resultado', 'sem registro')}"
                  for x in FLUXOS + REQUISITOS_E2E if (e2e.get(h, {}).get(x) or {}).get("resultado") != "ok"]
        gate(f"e2e-{h}", faltas)
    gate("perfis-independentes", [f"{h}: faltam " + ", ".join(p for p in PAPEIS if p not in config.resolver(h, b.name))
                                  for h in HARNESSES if any(p not in config.resolver(h, b.name) for p in PAPEIS)])
    if origem.is_dir():
        c = importacao.conferir(raiz, origem)
        faltas = [f"{k}: origem {v['origem']} × kg {v['kg']}" for k, v in c["diferencas"].items()]
        if not c["mesmoSnapshot"]:
            faltas.append("a origem mudou desde a última importação (ou nunca foi importada)")
    else:
        faltas = [f"origem não encontrada: {origem}"]
    gate("migracao-conferida", faltas)
    prontos = all(g["ok"] for g in gates)
    ativo = bool(autoridade and autoridade.get("ativo"))
    gate("aprovacao-humana", [] if ativo else ["cutover ainda não aprovado por uma pessoa"])
    return {"gates": gates, "prontoParaAprovacao": prontos, "autoridade": "kg" if ativo else "openspec",
            "fase0Concluida": prontos and ativo, "cutover": autoridade}


def aprovar(raiz, aprovado_por, confirmacao, origem=None, por=None, sessao=None):
    pedido = mudancas.Pedido(raiz, por, sessao)
    nome, frase = conformidade.aprovacao_humana(aprovado_por, confirmacao, pedido.por)
    r = situacao(raiz, origem)
    if not r["prontoParaAprovacao"]:
        faltas = [f"{g['gate']}: {g['faltas'][0]}" for g in r["gates"] if not g["ok"] and g["gate"] != "aprovacao-humana"]
        raise ErroNorma("CUTOVER_BLOQUEADO", "a fase 0 está incompleta — " + "; ".join(faltas[:6]), "gates",
                        "Cumpra os gates; o OpenSpec continua sendo a autoridade", extra={"gates": r["gates"]})
    with arquivos.transacao(pedido.base) as lote:
        registro = {"ativo": True, "aprovadoPor": nome, "confirmacao": frase, "em": pedido.agora, "por": pedido.por,
                    "sessao": pedido.sessao, "gates": r["gates"]}
        repo.gravar_registro(lote, "autoridade", registro)
    return {"autoridade": "kg", "cutover": registro,
            "proximosPassos": "Nada foi removido. Desative os comandos openspec/opsx nos harnesses quando quiser; o "
                              "histórico fica no git e 'kg migrar cutover-reverter' devolve a autoridade."}


def reverter(raiz, motivo, por=None, sessao=None):
    if not (motivo or "").strip():
        raise ErroNorma("MOTIVO_AUSENTE", "informe o motivo da reversão", "motivo")
    pedido = mudancas.Pedido(raiz, por, sessao)
    with arquivos.transacao(pedido.base) as lote:
        atual = repo.ler_registro(pedido.base, "autoridade", None)
        if not atual or not atual.get("ativo"):
            return {"autoridade": "openspec", "jaRevertido": True}
        repo.gravar_registro(lote, "autoridade", dict(atual, ativo=False, revertido={
            "motivo": motivo.strip()[:2000], "em": pedido.agora, "por": pedido.por}))
    return {"autoridade": "openspec"}
