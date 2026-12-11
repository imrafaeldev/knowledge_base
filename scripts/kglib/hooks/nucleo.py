"""Núcleo dos hooks de sessão (spec protocolo-agentes): briefing, estado por (host, sessão) e cobrança na parada.

Um só lugar decide; `claude.py`, `codex.py` e `opencode.py` só normalizam a entrada e formatam a saída. Falha é
silenciosa (o hook nunca derruba a sessão; `KG_DEBUG=1` ecoa no stderr) e `KG_HOOKS=0` desliga tudo. O estado por
sessão fica fora do repositório, num diretório temporário do sistema.
"""

from datetime import timedelta
import hashlib
import json
import os
from pathlib import Path
import re
import tempfile

MAX_MOTIVO = 280
LIMITE_ATENCAO = 5
LEMBRETE = ("fluxo do kg: consulte antes de explorar (kg_contexto), confirme na fonte o que estiver vencido ou "
            "suspeito e registre ao final (kg_registrar); nada de valor? declare kg_nada_a_registrar.")

MOTIVO_COBRANCA = (
    "Esta sessão alterou arquivos e ainda não gravou nada no kg. Registre o conhecimento não trivial "
    "(com fonte e ligado a nós existentes, kg_registrar) ou declare o fim com kg_nada_a_registrar "
    f"(motivo obrigatório, host={{host}}, sessao={{sessao}}) e encerre."
)


def hooks_ativos():
    return os.environ.get("KG_HOOKS", "1") != "0"


def _chave(sessao):
    """Nome de arquivo estável e seguro para o id de sessão do host (sha256: `hash()` é randomizado por processo)."""
    limpo = re.sub(r"[^a-zA-Z0-9_-]", "-", str(sessao))[:60]
    digest = hashlib.sha256(str(sessao).encode("utf-8")).hexdigest()[:8]
    return f"{limpo}-{digest}"


def caminho_estado(host, sessao):
    base = Path(os.environ.get("XDG_RUNTIME_DIR") or tempfile.gettempdir())
    return base / f"kg-hook-{host}-{_chave(sessao)}.json"


def ler_estado(host, sessao):
    c = caminho_estado(host, sessao)
    try:
        return json.loads(c.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return {}


def gravar_estado(host, sessao, estado):
    caminho_estado(host, sessao).write_text(json.dumps(estado, ensure_ascii=False), encoding="utf-8")


def _repo_do_cwd(raiz, cwd):
    """Repositório citado pelas fontes a partir do diretório da sessão (enginex-projects/<repo> ou <repo>/...)."""
    try:
        partes = Path(cwd).resolve().relative_to(Path(raiz).resolve()).parts
    except (ValueError, OSError):
        return None
    if not partes:
        return None
    if partes[0] == "enginex-projects" and len(partes) > 1:
        return partes[1]
    return partes[0] if partes[0] not in ("data", "docs", "knowledge", "scripts", "openspec") else None


def _atencao(grafo, repo, agora):
    """Até LIMITE_ATENCAO ids (e o total) de itens suspeito/vencido cujas fontes citam o repositório."""
    from .. import ciclo as mod_ciclo

    ids = []
    for colecao in ("nos", "arestas"):
        for item in grafo.get(colecao, []):
            if mod_ciclo.status_efetivo(item, agora) not in ("suspeito", "vencido"):
                continue
            fontes = item.get("fontes") or []
            if not any(f.get("repo") == repo or f.get("caminho", "").startswith(f"{repo}/") for f in fontes):
                continue
            ids.append(f"{item['id']} ({mod_ciclo.status_efetivo(item, agora)})")
    return ids[:LIMITE_ATENCAO], len(ids)


def _tarefas_recentes(dir_dados, agora):
    """Até 3 tarefas com atividade nos últimos 7 dias (eventos do diário com `tarefa`)."""
    from .. import diario

    try:
        r = diario.consultar(dir_dados, {"desde": (agora - timedelta(days=7)).strftime("%Y-%m-%dT%H:%M:%SZ")})
    except Exception:  # noqa: BLE001 — o briefing nunca derruba a sessão
        return []
    vistas = []
    for e in r.get("eventos", []):
        t = e.get("tarefa")
        if t and t not in vistas:
            vistas.append(t)
        if len(vistas) == 3:
            break
    return vistas


def briefing(raiz, dir_dados, cwd, agora=None):
    """Briefing de no máximo 15 linhas: projeto, tarefas recentes, atenção do repositório e o lembrete do fluxo."""
    from .. import armazenamento

    agora = agora or _agora()
    try:  # graph.json do projeto, direto: o briefing nunca depende de env nem derruba a sessão
        grafo = json.loads((Path(dir_dados) / "graph.json").read_text(encoding="utf-8"))
    except (OSError, ValueError):
        grafo = {"nos": [], "arestas": []}
    atual = armazenamento.nome_projeto(raiz)
    linhas = [f"kg — projeto {atual}"]
    try:
        outros = [n for n in armazenamento.listar_projetos() if n != atual]
        if outros:
            linhas.append(f"outros projetos: {', '.join(outros)} (passe 'projeto' nas ferramentas do kg)")
    except OSError:
        pass
    try:
        tarefas = _tarefas_recentes(dir_dados, agora)
        if tarefas:
            linhas.append(f"tarefas com atividade (7 d): {', '.join(tarefas)}")
    except Exception:  # noqa: BLE001
        pass
    repo = _repo_do_cwd(raiz, cwd)
    if repo:
        ids, total = _atencao(grafo, repo, agora)
        if total:
            linhas.append(f"atenção — {total} itens vencidos/suspeitos com fonte em {repo}; confirme na fonte:")
            linhas += [f"  - {i}" for i in ids]
    linhas.append(LEMBRETE)
    return "\n".join(linhas)


def _agora():
    from .. import ciclo

    return ciclo.agora_dt()


def _iso(dt):
    from .. import ciclo

    return ciclo.formatar(dt)


def inicio(host, sessao, raiz, dir_dados, cwd, agora=None, origem=None):
    """Briefing do início (ou da compactação, que não reseta o estado da sessão)."""
    agora = agora or _agora()
    est = ler_estado(host, sessao)
    est.setdefault("inicio", _iso(agora))
    est.setdefault("editou", False)
    est.setdefault("cobrado", False)
    gravar_estado(host, sessao, est)
    return briefing(raiz, dir_dados, cwd, agora)


def editou(host, sessao):
    """Marca a edição; sai rápido (o resultado da ferramenta do agente não pode esperar)."""
    est = ler_estado(host, sessao)
    if not est:
        est = {"inicio": _iso(_agora())}  # hook instalado no meio da sessão: vale o primeiro evento visto
    est["editou"] = True
    gravar_estado(host, sessao, est)


def _declarou(dir_dados, host, sessao, desde_iso):
    caminho = Path(dir_dados) / "sessoes.jsonl"
    if not caminho.is_file():
        return False
    for linha in caminho.read_text(encoding="utf-8").splitlines():
        try:
            e = json.loads(linha)
        except ValueError:
            continue
        if e.get("host") == host and e.get("sessao") == sessao and (e.get("em") or "") >= desde_iso:
            return True
    return False


def _gravou(dir_dados, host, desde_iso):
    """O agente do host gravou algo (grafo ou canvas) desde o início: o diário é a fonte."""
    from .. import diario

    if not Path(dir_dados).is_dir():
        return False  # projeto inexistente: nada gravado nele
    try:
        r = diario.consultar(dir_dados, {"desde": desde_iso, "por": [host]})
    except Exception:  # noqa: BLE001 — verificação falhou: não cobra (spec)
        return True
    return bool(r.get("eventos"))


def _todos_os_dados(dir_dados):
    """O projeto da sessão primeiro e depois os demais: o agente pode ter gravado em outro projeto pelo MCP."""
    from .. import armazenamento

    dirs = [Path(dir_dados)]
    try:
        dirs += [armazenamento.repo_kg() / "data" / n for n in armazenamento.listar_projetos()]
    except OSError:
        pass
    vistos, saida = set(), []
    for d in dirs:
        chave = d.resolve()
        if chave not in vistos:
            vistos.add(chave)
            saida.append(d)
    return saida


def parada(host, sessao, dir_dados, continuado=False, agora=None):
    """Motivo da cobrança, ou None para seguir a parada. Uma vez por sessão; subagentes ficam de fora."""
    agora = agora or _agora()
    est = ler_estado(host, sessao)
    if not est.get("editou") or est.get("cobrado") or continuado:
        return None
    for d in _todos_os_dados(dir_dados):
        if _gravou(d, host, est["inicio"]) or _declarou(d, host, sessao, est["inicio"]):
            return None
    est["cobrado"] = True
    gravar_estado(host, sessao, est)
    return MOTIVO_COBRANCA.format(host=host, sessao=sessao)


def compactar():
    """Instrução para o resumo da compactação preservar o que a sessão usou do kg (gancho do opencode)."""
    return ("Ao resumir, preserve os ids do kg citados (nós, arestas, canvases) e o que ainda falta registrar ao "
            "final da tarefa (kg_registrar, ou kg_nada_a_registrar se nada de valor).")


def nada_a_registrar(dir_dados, motivo, host=None, sessao=None, agora=None):
    """Declaração append-only em sessoes.jsonl; satisfaz a cobrança da sessão sem tocar no grafo."""
    from .. import armazenamento, autoria

    if not (motivo or "").strip():
        raise ValueError("motivo obrigatório")
    if len(motivo) > MAX_MOTIVO:
        raise ValueError(f"motivo além de {MAX_MOTIVO} caracteres")
    registro = {"em": _iso(agora or _agora()), "autor": autoria.autor(), "host": host, "sessao": sessao,
                "motivo": motivo.strip()}
    caminho = Path(dir_dados) / "sessoes.jsonl"
    caminho.parent.mkdir(parents=True, exist_ok=True)
    with caminho.open("a", encoding="utf-8") as f:
        f.write(json.dumps(registro, ensure_ascii=False) + "\n")
    return registro
