"""Leitura econômica (spec conhecimento-canvas/integracao-agentes, "respostas enxutas").

Camada pura de pós-processamento, aplicada depois do servico: projeção de campos de topo, formato compacto, etag do
conteúdo gravado, truncamento de textos longos e cursores opacos de paginação. Sem os parâmetros, nada muda.
"""

import base64
import copy
import hashlib
import json

from . import ciclo
from .canvas_dsl import ErroDSL

# campos que kg_mostrar/canvas_obter acrescentam só na leitura: nunca entram no etag
DERIVADOS = ("natureza", "statusEfetivo", "vencido", "dominioSugerido", "possiveisDuplicatas", "relacoes", "canvases",
             "redirecionaPara", "absorveu", "apoioSuspeito")
OPCOES = ("campos", "formato", "se_diferente_de", "cursor", "max_caracteres")


def opcoes_de(p):
    """Extrai as opções de leitura econômica de um dict de parâmetros (ausentes ficam de fora)."""
    return {k: p[k] for k in OPCOES if p.get(k) is not None}


def _canonico(valor):
    return json.dumps(valor, ensure_ascii=False, sort_keys=True, separators=(",", ":"))


def etag(item):
    """SHA-256 (12 hex) do conteúdo gravado do item, sem os campos calculados na leitura; canvas inclui a revisão."""
    base = {k: v for k, v in item.items() if k not in DERIVADOS and k != "etag"}
    return hashlib.sha256(_canonico(base).encode("utf-8")).hexdigest()[:12]


def compactar(item, agora=None):
    """Formato compacto: sem históricos e volumes de sistema; `ciclo` resumido em status efetivo, nível e validadoEm."""
    saida = copy.deepcopy(item)
    c = saida.get("ciclo")
    if isinstance(c, dict):
        quando = ciclo.parse_data(agora) if isinstance(agora, str) else agora
        saida["ciclo"] = {"status": ciclo.status_efetivo(item, quando), "nivel": c.get("nivel", 0),
                          "validadoEm": c.get("validadoEm")}
    for k in ("historico", "impressoes"):
        saida.pop(k, None)
    return saida


def projetar(item, campos):
    """Só os campos de topo pedidos (mais id e etag); os inexistentes voltam em `camposIgnorados`."""
    if not campos:
        return copy.deepcopy(item), []
    ignorados = [c for c in campos if c not in item]
    saida = {"id": item["id"]}
    if "etag" in item and "etag" not in campos:
        saida["etag"] = item["etag"]
    for c in campos:
        if c in item:
            saida[c] = copy.deepcopy(item[c])
    return saida, ignorados


def _cortar_blocos(blocos, max_caracteres):
    for b in blocos:
        if isinstance(b, dict) and isinstance(b.get("texto"), str) and len(b["texto"]) > max_caracteres:
            original = len(b["texto"])
            b["texto"] = b["texto"][:max_caracteres]
            b["truncados"] = {"texto": {"truncado": True, "tamanhoOriginal": original}}


def truncar(item, max_caracteres):
    """Corta `detalhes` e os textos dos blocos (topo e seções) acima do limite, marcando cada corte."""
    if not max_caracteres or max_caracteres <= 0:
        return copy.deepcopy(item)
    saida = copy.deepcopy(item)
    cortes = {}
    if isinstance(saida.get("detalhes"), str) and len(saida["detalhes"]) > max_caracteres:
        original = len(saida["detalhes"])
        saida["detalhes"] = saida["detalhes"][:max_caracteres]
        cortes["detalhes"] = {"truncado": True, "tamanhoOriginal": original}
    if isinstance(saida.get("blocos"), list):
        _cortar_blocos(saida["blocos"], max_caracteres)
    for s in saida.get("secoes") or []:
        if isinstance(s, dict) and isinstance(s.get("blocos"), list):
            _cortar_blocos(s["blocos"], max_caracteres)
    if cortes:
        saida["truncados"] = cortes
    return saida


def aplicar_item(item, opcoes=None, agora=None):
    """Leitura de um item (kg_mostrar/canvas_obter): etag, `se_diferente_de`, `formato`, `campos` e `max_caracteres`."""
    opcoes = opcoes or {}
    e = etag(item)
    if opcoes.get("se_diferente_de") == e:
        r = {"inalterado": True, "etag": e}
        if "revisao" in item:
            r["revisao"] = item["revisao"]
        return r
    saida = dict(item, etag=e)
    if opcoes.get("formato") == "compacto":
        saida = compactar(saida, agora)
    if opcoes.get("campos"):
        saida, ignorados = projetar(saida, opcoes["campos"])
        if ignorados:
            saida["camposIgnorados"] = ignorados
    return truncar(saida, opcoes.get("max_caracteres"))


def aplicar_itens(itens, opcoes=None, agora=None):
    """Leitura de uma lista (kg_buscar/kg_pendentes/canvas_listar/kg_vizinhos): `campos`/`formato` por item."""
    opcoes = opcoes or {}
    if not opcoes:
        return itens
    saida = []
    for item in itens:
        x = compactar(item, agora) if opcoes.get("formato") == "compacto" else item
        if opcoes.get("campos"):
            x, ignorados = projetar(x, opcoes["campos"])
            if ignorados:
                x["camposIgnorados"] = ignorados
        saida.append(truncar(x, opcoes.get("max_caracteres")))
    return saida


def assinatura(raiz, com_canvas=False):
    """Carimbo que muda quando o grafo (e, opcionalmente, os canvases) muda: `geradoEm` + mtime do diretório."""
    from . import armazenamento, canvas

    partes = [armazenamento.carregar(raiz).get("geradoEm") or ""]
    if com_canvas:
        try:
            partes.append(str(canvas.dir_canvas(raiz).stat().st_mtime_ns))
        except OSError:
            partes.append("")
    return "|".join(partes)


def codificar_cursor(d):
    return base64.urlsafe_b64encode(json.dumps(d, separators=(",", ":")).encode("utf-8")).decode("ascii").rstrip("=")


def decodificar_cursor(cursor):
    try:
        return json.loads(base64.urlsafe_b64decode(cursor + "=" * (-len(cursor) % 4)))
    except Exception:
        raise ErroDSL("CURSOR_INVALIDO", "cursor ilegível; repita a leitura sem cursor", "cursor", "") from None


def paginar(itens, posicao, limite, cursor, assinatura_atual, total=None):
    """Fatia `itens` a partir de `posicao`; devolve (página, extras com `proximoCursor`/`grafoAlterado`).

    Com cursor de outra assinatura, a página segue pela posição e a resposta marca `grafoAlterado`.
    `total` (quando a lista vem limitada pela consulta) conta os resultados que ficaram de fora.
    """
    extras = {}
    if cursor:
        d = decodificar_cursor(cursor)
        if d.get("assinatura") and d["assinatura"] != assinatura_atual:
            extras["grafoAlterado"] = True
    total = len(itens) if total is None else total
    limite = int(limite) if limite else 0
    if limite > 0:
        pagina = itens[posicao:posicao + limite]
        if posicao + limite < total:
            extras["proximoCursor"] = codificar_cursor({"posicao": posicao + limite, "assinatura": assinatura_atual})
    else:
        pagina = itens[posicao:]
    return pagina, extras


def posicao_do_cursor(cursor, assinatura_atual):
    """Onde a leitura continua e se o grafo mudou desde o cursor; sem cursor, (0, {})."""
    if not cursor:
        return 0, {}
    d = decodificar_cursor(cursor)
    extras = {"grafoAlterado": True} if d.get("assinatura") and d["assinatura"] != assinatura_atual else {}
    return max(0, int(d.get("posicao") or 0)), extras
