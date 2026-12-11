"""Similaridade entre nós para detectar quase duplicatas (spec grafo-conhecimento/modelo, "Detecção de quase duplicatas").

Cada nó vira um vetor de radicais (a mesma normalização e radicalização PT/EN da busca) com peso por campo: os radicais
do nome (título e apelidos) valem `PESO_NOME`, os do resumo `PESO_RESUMO`. A similaridade é o cosseno entre os vetores,
mais `BONUS_SLUG` quando os slugs dos ids estão a até `DISTANCIA_SLUG` edições, limitada a 1. Só se comparam nós do mesmo
tipo ou de tipos compatíveis (`conceito`, `pesquisa` e `decisao` entre si). Nada aqui grava o grafo.
"""

import math

from .busca import distancia, radicais

LIMIAR_RECUSA = 0.85     # criação recusada com NO_PROVAVEL_DUPLICADO
LIMIAR_AVISO = 0.6       # criação aceita com aviso
LIMIAR_LEITURA = 0.75    # `possiveisDuplicatas` no mostrar e pares da manutenção
PESO_NOME = 3
PESO_RESUMO = 1
BONUS_SLUG = 0.1
DISTANCIA_SLUG = 3
# Tipos em que a mesma ideia costuma ser registrada com rótulos diferentes; os demais só se comparam com o próprio tipo.
GRUPO_COMPATIVEL = frozenset({"conceito", "pesquisa", "decisao"})
# Palavras funcionais PT/EN (já sem acento): repetem-se em quase todo título e resumo e inflariam o cosseno entre
# nós sem relação (calibração sobre o enginex, tests/apoio/calibrar_duplicatas.py).
VAZIAS = frozenset("""
a o e as os um uma uns umas de do da dos das em no na nos nas num numa por pelo pela pelos pelas para pra com sem
sob sobre entre ate ao aos que se ou mas nao sim ja como mais menos muito cada todo toda todos todas ser estar ter
eh e foi sao esta este esse essa isso isto ele ela eles elas seu sua seus suas lhe quando onde qual quais
the of and or to in on at by for with from as is are be this that it its an not no via vs
""".split())


def compativeis(tipo_a, tipo_b):
    """Tipos que entram na comparação: o mesmo tipo, ou ambos no grupo conceito/pesquisa/decisao."""
    return tipo_a == tipo_b or (tipo_a in GRUPO_COMPATIVEL and tipo_b in GRUPO_COMPATIVEL)


def _termos(texto):
    """Radicais significativos: sem palavras funcionais nem letras soltas (números, mesmo de um dígito, ficam:
    "Conceito 1" e "Conceito 2" são fatos diferentes)."""
    return {r for r in radicais(texto) if r not in VAZIAS and (len(r) > 1 or r.isdigit())}


def vetor(no):
    """Vetor esparso {radical: peso} do nó (presença por campo: nome = título + apelidos; resumo)."""
    nome = _termos(no.get("titulo") or "")
    for a in no.get("apelidos") or []:
        nome |= _termos(a)
    v = {t: PESO_NOME for t in nome}
    for t in _termos(no.get("resumo") or ""):
        v[t] = v.get(t, 0) + PESO_RESUMO
    return v


def _norma(v):
    return math.sqrt(sum(x * x for x in v.values()))


def cosseno(a, b, na=None, nb=None):
    if not a or not b:
        return 0.0
    if len(a) > len(b):
        a, b, na, nb = b, a, nb, na
    produto = sum(x * b[t] for t, x in a.items() if t in b)
    if not produto:
        return 0.0
    return produto / ((na or _norma(a)) * (nb or _norma(b)))


def slug(no_id):
    return (no_id or "").split(":", 1)[-1]


def slugs_proximos(id_a, id_b):
    return distancia(slug(id_a), slug(id_b), DISTANCIA_SLUG) <= DISTANCIA_SLUG


def _arredondar(x):
    return math.floor(x * 1000 + 0.5) / 1000


class Preparado:
    """Nó com vetor e norma pré-calculados (para comparar um contra muitos sem refazer a radicalização)."""

    __slots__ = ("no", "vetor", "norma")

    def __init__(self, no):
        self.no = no
        self.vetor = vetor(no)
        self.norma = _norma(self.vetor)


def similaridade(a, b):
    """Similaridade em [0, 1] entre dois nós (dicts ou `Preparado`); 0 quando os tipos não são compatíveis."""
    pa = a if isinstance(a, Preparado) else Preparado(a)
    pb = b if isinstance(b, Preparado) else Preparado(b)
    if not compativeis(pa.no.get("tipo"), pb.no.get("tipo")):
        return 0.0
    s = cosseno(pa.vetor, pb.vetor, pa.norma, pb.norma)
    if s and slugs_proximos(pa.no.get("id"), pb.no.get("id")):
        s += BONUS_SLUG
    return _arredondar(min(1.0, s))


def distintos(a, b):
    """Par declarado distinto (em qualquer um dos dois lados)."""
    return b.get("id") in (a.get("distintoDe") or []) or a.get("id") in (b.get("distintoDe") or [])


def _elegivel(no):
    return no.get("ciclo", {}).get("status") != "obsoleto"


def candidatos(grafo, no, limiar=LIMIAR_AVISO, ignorar=()):
    """Nós não obsoletos de tipo compatível com similaridade >= limiar ao `no` (que pode ainda não estar no grafo),
    sem o próprio nó, sem os ids em `ignorar` e sem os declarados distintos. Ordem: mais similar primeiro."""
    alvo = Preparado(no)
    ignorar = set(ignorar or ())
    saida = []
    for outro in grafo.get("nos", []):
        oid = outro.get("id")
        if oid == no.get("id") or oid in ignorar or not _elegivel(outro) or distintos(no, outro):
            continue
        if not compativeis(no.get("tipo"), outro.get("tipo")):
            continue
        s = similaridade(alvo, Preparado(outro))
        if s >= limiar:
            saida.append({"id": oid, "titulo": outro.get("titulo"), "tipo": outro.get("tipo"), "similaridade": s})
    saida.sort(key=lambda c: (-c["similaridade"], c["id"]))
    return saida


def pares(grafo, limiar=LIMIAR_LEITURA):
    """Todos os pares prováveis do grafo (não obsoletos, tipos compatíveis, não distintos), do mais similar ao menos."""
    preparados = [Preparado(n) for n in grafo.get("nos", []) if _elegivel(n)]
    saida = []
    for i, a in enumerate(preparados):
        for b in preparados[i + 1:]:
            if not compativeis(a.no.get("tipo"), b.no.get("tipo")) or distintos(a.no, b.no):
                continue
            s = similaridade(a, b)
            if s >= limiar:
                x, y = sorted((a.no, b.no), key=lambda n: n["id"])
                saida.append({"a": {"id": x["id"], "titulo": x.get("titulo"), "tipo": x.get("tipo")},
                              "b": {"id": y["id"], "titulo": y.get("titulo"), "tipo": y.get("tipo")},
                              "similaridade": s})
    saida.sort(key=lambda p: (-p["similaridade"], p["a"]["id"], p["b"]["id"]))
    return saida
