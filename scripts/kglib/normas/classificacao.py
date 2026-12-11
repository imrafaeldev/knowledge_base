"""Rubrica de classificação de tarefas: risco e estrutura do trabalho, nunca o tamanho da descrição.

Cada critério vale de 0 (nenhum) a 3 (máximo); em `testabilidade`, 0 é fácil de testar e 3 é quase impossível.
O orquestrador coordena e não é um nível.
"""

from . import ErroNorma
from .modelo import NIVEIS

CRITERIOS = ("risco", "ambiguidade", "alcance", "concorrencia", "criticidade", "testabilidade")
DESCRICAO = {
    "simples": "alteração localizada e reversível",
    "medio": "implementação convencional",
    "alto": "integração ou refatoração com múltiplos componentes",
    "complexo": "arquitetura, invariantes críticas, concorrência ou migração delicada",
}


def conferir_criterios(criterios):
    if not isinstance(criterios, dict) or set(criterios) - set(CRITERIOS):
        raise ErroNorma("CLASSIFICACAO_INVALIDA", "critérios inválidos", "criterios",
                        "Use " + ", ".join(CRITERIOS) + " com valores de 0 a 3")
    saida = {}
    for k in CRITERIOS:
        v = criterios.get(k, 0)
        if isinstance(v, bool) or not isinstance(v, int) or not 0 <= v <= 3:
            raise ErroNorma("CLASSIFICACAO_INVALIDA", f"{k} deve ser um inteiro de 0 a 3", f"criterios.{k}")
        saida[k] = v
    return saida


def sugerir(criterios):
    """(nível sugerido, motivos) pelas regras da rubrica."""
    c = conferir_criterios(criterios)
    if motivos := [f"{k}={c[k]}" for k, minimo in (("concorrencia", 2), ("criticidade", 3), ("risco", 3))
                   if c[k] >= minimo]:
        return "complexo", motivos
    if motivos := [f"{k}={c[k]}" for k, minimo in (("alcance", 2), ("risco", 2), ("criticidade", 2), ("ambiguidade", 3),
                                                   ("testabilidade", 3)) if c[k] >= minimo]:
        return "alto", motivos
    limites = {"risco": 1, "ambiguidade": 1, "alcance": 0, "concorrencia": 0, "criticidade": 0, "testabilidade": 1}
    if motivos := [f"{k}={c[k]}" for k, maximo in limites.items() if c[k] > maximo]:
        return "medio", motivos
    return "simples", ["alteração localizada, reversível e testável"]


def classificar(dados):
    """{nivel, justificativa, criterios?, sugerido?} validado a partir da proposta do agente."""
    if not isinstance(dados, dict):
        raise ErroNorma("CLASSIFICACAO_INVALIDA", "classificação deve ser um objeto", "classificacoes")
    justificativa = (dados.get("justificativa") or "").strip()
    if not justificativa:
        raise ErroNorma("CLASSIFICACAO_SEM_MOTIVO", "a classificação exige justificativa", "justificativa",
                        "Explique risco, ambiguidade, alcance, concorrência, criticidade ou testabilidade")
    saida = {"justificativa": justificativa[:1000]}
    sugerido = None
    if dados.get("criterios") is not None:
        saida["criterios"] = conferir_criterios(dados["criterios"])
        sugerido = sugerir(saida["criterios"])[0]
    nivel = dados.get("nivel") or sugerido
    if nivel not in NIVEIS:
        raise ErroNorma("CLASSIFICACAO_INVALIDA", f"nível inválido: {nivel!r}", "nivel",
                        "Use " + ", ".join(NIVEIS) + " (o orquestrador não é um nível)")
    saida["nivel"] = nivel
    if sugerido and sugerido != nivel:
        saida["sugerido"] = sugerido
    return saida
