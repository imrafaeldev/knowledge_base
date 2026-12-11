"""Ciclo opcional GLM (implementa) → Muse (audita) para tarefas visuais de UI.

Não condiciona a conclusão de tarefas. Para quem pede a auditoria:

- ``e_visual`` detecta tarefas visuais (texto e/ou arquivos alterados).
- ``abrir`` registra o ciclo; ``registrar_auditoria`` valida o relatório do Muse;
- ``registrar_testes`` marca o resultado dos testes técnicos;
- ``fechar`` só sai com 0 quando a auditoria aprovou E os testes passaram.

Regras blindadas (validadas em testes):

- Muse nunca aprova sem screenshots de implementação renderizada.
- Auditoria ``bloqueada`` (captura ou modelo falhou) nunca conta como aprovação.
- Cada correção exige nova auditoria das áreas afetadas (novo ``ciclo``).
- Limite de ciclos de correção (padrão 3, configurável); esgotado, o estado
  vai a ``pendente`` e o fecho continua recusado.
- Tarefas exclusivamente de backend são isentas (``e_visual`` devolve False).

Estado: JSON em ``$KG_UI_DIR`` (ou runtime dir do sistema), um arquivo por
tarefa, compartilhado entre as sessões do GLM e do Muse. O conteúdo final
(decisões, problemas, correções) vai ao grafo pelos mecanismos existentes
(``kg_adicionar_no``/``kg_ligar`` + canvas); veja ``resumo_para_kg``.
"""

import json
import os
import re
import tempfile
from pathlib import Path

from . import ErroKG

MAX_CICLOS_PADRAO = 3
VEREDITOS = ("aprovado", "reprovado", "bloqueado")
SEVERIDADES = ("bloqueante", "alta", "media", "baixa", "sugestao")
SEVERIDADES_REPROVAM = ("bloqueante", "alta", "media")

# Caminhos que quase sempre mudam apresentação quando tocados.
PADROES_ARQUIVO_VISUAL = (
    r"\.css$", r"\.scss$", r"\.less$",
    r"viewer/", r"visualizador", r"canvas\.html$", r"leitor/",
    r"\.tsx$", r"\.jsx$", r"\.vue$", r"\.svelte$",
    r"templates?/", r"static/css", r"assets/css", r"styles?/",
    r"tema\.js$", r"temas\.css$", r"app\.css$", r"canvas\.css$",
)

# Sinais de apresentação visual no texto da tarefa (pt-BR e EN).
PADROES_TEXTO_VISUAL = (
    r"layout", r"css", r"interface", r"\bui\b", r"usuário", r"usuario",
    r"visual", r"tela\b", r"página", r"pagina", r"responsiv",
    r"tipografia", r"fonte\b", r"espaçamento", r"espacamento",
    r"alinhamento", r"alinhar", r"\bcor\b", r"cores", r"overflow",
    r"quebra de linha", r"mobile", r"m[oó]vel", r"desktop", r"viewport",
    r"componente", r"botão", r"botao", r"menu\b", r"cabeçalho",
    r"rodapé", r"rodape", r" vacc? ", r"screenshot", r"pixel",
    r"tema\b", r"temas", r"contraste", r"acessibilidade visual",
    r"front-?end", r"estilo\b", r"estilos", r"design\b", r"rolagem",
    r"corta", r"cortad", r"affordance",
)

# Sinais fortes de backend puro (só isentam quando NÃO há sinal visual).
PADROES_TEXTO_BACKEND = (
    r"migraç", r"migration", r"endpoint.*json", r"\bsql\b", r"query\b",
    r"índice de banco", r"rollback", r"seed\b", r"cron\b",
)

_RX_VISUAL_ARQ = [re.compile(p, re.IGNORECASE) for p in PADROES_ARQUIVO_VISUAL]
_RX_VISUAL_TXT = [re.compile(p, re.IGNORECASE) for p in PADROES_TEXTO_VISUAL]
_RX_BACKEND = [re.compile(p, re.IGNORECASE) for p in PADROES_TEXTO_BACKEND]


def e_visual(texto_tarefa="", arquivos=()):
    """True quando a tarefa cria ou altera apresentação visual.

    Toca arquivo visual OU menciona apresentação → visual. Texto só de
    backend sem nenhum sinal visual → isento (False).
    """
    texto = texto_tarefa or ""
    arqs = list(arquivos or [])
    if any(rx.search(a) for a in arqs for rx in _RX_VISUAL_ARQ):
        return True
    if any(rx.search(texto) for rx in _RX_VISUAL_TXT):
        return True
    return False


def dir_estado():
    """Diretório do estado dos ciclos (compartilhado entre sessões)."""
    base = os.environ.get("KG_UI_DIR") or os.environ.get("XDG_RUNTIME_DIR") or tempfile.gettempdir()
    d = Path(base) / "kg-ui-ciclos"
    d.mkdir(parents=True, exist_ok=True)
    return d


def slug_tarefa(tarefa):
    slug = re.sub(r"[^a-z0-9]+", "-", (tarefa or "geral").lower()).strip("-")
    return slug or "geral"


def caminho_estado(tarefa):
    return dir_estado() / f"{slug_tarefa(tarefa)}.json"


def carregar(tarefa):
    caminho = caminho_estado(tarefa)
    if not caminho.is_file():
        raise ErroKG(f"sem ciclo aberto para a tarefa {tarefa!r}; rode 'kg ui abrir --tarefa {tarefa}'")
    try:
        return json.loads(caminho.read_text(encoding="utf-8"))
    except json.JSONDecodeError as e:
        raise ErroKG(f"estado do ciclo de {tarefa!r} corrompido: {e}")


def _salvar(estado):
    caminho_estado(estado["tarefa"]).write_text(
        json.dumps(estado, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    return estado


def abrir(tarefa, requisitos="", referencias=(), arquivos=(), max_ciclos=MAX_CICLOS_PADRAO, por=None):
    """Abre o ciclo de uma tarefa visual. Falha se a tarefa for isenta."""
    if not e_visual(f"{tarefa} {requisitos}", arquivos):
        raise ErroKG(f"tarefa {tarefa!r} não parece visual; auditoria de UI não exigida")
    try:
        max_ciclos = int(max_ciclos)
    except (TypeError, ValueError):
        raise ErroKG("max-ciclos deve ser inteiro")
    if max_ciclos < 1:
        raise ErroKG("max-ciclos deve ser >= 1")
    estado = {"tarefa": tarefa, "requisitos": requisitos,
              "referencias": list(referencias or []),
              "max_ciclos": max_ciclos, "ciclo": 1,
              "status": "em-implementacao", "auditorias": [],
              "testes_ok": False, "aberto_por": por}
    return _salvar(estado)


def _validar_relatorio(relatorio):
    if not isinstance(relatorio, dict):
        raise ErroKG("relatório de auditoria deve ser um objeto JSON")
    veredito = relatorio.get("veredito")
    if veredito not in VEREDITOS:
        raise ErroKG(f"veredito deve ser um de {VEREDITOS}; veio {veredito!r}")
    telas = relatorio.get("screenshots") or []
    if not isinstance(telas, list):
        raise ErroKG("screenshots deve ser uma lista")
    for t in telas:
        if not isinstance(t, dict) or not t.get("arquivo"):
            raise ErroKG("cada screenshot precisa de ao menos 'arquivo'")
    achados = relatorio.get("achados") or []
    if not isinstance(achados, list):
        raise ErroKG("achados deve ser uma lista")
    for a in achados:
        if not isinstance(a, dict):
            raise ErroKG("cada achado deve ser um objeto")
        if a.get("severidade") not in SEVERIDADES:
            raise ErroKG(f"severidade deve ser uma de {SEVERIDADES}; veio {a.get('severidade')!r}")
        for campo in ("localizacao", "evidencia", "correcao"):
            if not a.get(campo):
                raise ErroKG(f"achado sem {campo!r}: {a}")
    graves = [a for a in achados if a.get("severidade") in SEVERIDADES_REPROVAM]
    if veredito == "aprovado":
        # shortcut: aprovado com screenshots ausentes ou achado grave é relatório inventado.
        if not telas:
            raise ErroKG("aprovação sem screenshots: o Muse não pode aprovar sem inspecionar implementação renderizada")
        if graves:
            raise ErroKG("aprovação com achado grave pendente: corrija antes de aprovar")
    if veredito == "bloqueado" and not relatorio.get("motivo"):
        raise ErroKG("auditoria bloqueada exige 'motivo' (o que falhou: captura, modelo, ambiente)")
    return veredito, telas, achados


def registrar_auditoria(tarefa, relatorio, por=None):
    """Registra a auditoria do Muse e avança o estado. Devolve o estado novo."""
    estado = carregar(tarefa)
    if estado["status"] in ("aprovado", "pendente"):
        raise ErroKG(f"ciclo de {tarefa!r} já encerrado como {estado['status']}; abra nova tarefa para continuar")
    veredito, _telas, achados = _validar_relatorio(relatorio)
    auditoria = {"ciclo": estado["ciclo"], "veredito": veredito,
                 "screenshots": relatorio.get("screenshots") or [],
                 "achados": achados, "resumo": relatorio.get("resumo", ""),
                 "motivo": relatorio.get("motivo", ""), "por": por}
    estado["auditorias"].append(auditoria)
    if veredito == "aprovado":
        estado["status"] = "aprovado"
    elif veredito == "bloqueado":
        estado["status"] = "bloqueado"
    else:  # reprovado: nova correção exige nova auditoria
        if estado["ciclo"] >= estado["max_ciclos"]:
            estado["status"] = "pendente"  # limite esgotado: reporta pendências, sem aprovar
        else:
            estado["ciclo"] += 1
            estado["status"] = "em-correcao"
    return _salvar(estado)


def registrar_testes(tarefa, ok):
    """Marca o resultado dos testes técnicos (portão de fecho)."""
    estado = carregar(tarefa)
    estado["testes_ok"] = bool(ok)
    return _salvar(estado)


def pode_fechar(tarefa):
    """(ok, motivo): o portão real. ok=True só com auditoria aprovada + testes ok."""
    try:
        estado = carregar(tarefa)
    except ErroKG as e:
        return False, str(e)
    if estado["status"] != "aprovado":
        return False, (f"ciclo de {tarefa!r} em {estado['status']}: "
                       "GLM não conclui tarefa visual sem aprovação do Muse")
    if not estado["testes_ok"]:
        return False, "testes técnicos ainda não passaram"
    return True, "auditoria aprovada e testes passaram"


def resumo_para_kg(tarefa):
    """Carga para persistir decisões/problemas/correções no grafo (nós + canvas)."""
    estado = carregar(tarefa)
    problemas, correcoes = [], []
    for a in estado["auditorias"]:
        for ach in a["achados"]:
            problemas.append(f"[ciclo {a['ciclo']}/{ach['severidade']}] {ach['localizacao']}: {ach['evidencia']}")
            correcoes.append(f"[ciclo {a['ciclo']}] {ach['correcao']}")
    return {"tarefa": tarefa, "status": estado["status"], "ciclos": estado["ciclo"],
            "max_ciclos": estado["max_ciclos"], "testes_ok": estado["testes_ok"],
            "problemas": problemas, "correcoes": correcoes,
            "screenshots": [t["arquivo"] for a in estado["auditorias"] for t in a["screenshots"]]}
