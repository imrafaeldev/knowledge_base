"""Consulta reversa do conhecimento que cita um arquivo ou diretório."""

from pathlib import Path, PurePosixPath
import hashlib
import json
import os
import tempfile
import fcntl

from . import ErroKG, armazenamento, canvas, ciclo, fontes

FONTES_MAX = 20


def _normalizar(caminho):
    texto = str(caminho or "").replace("\\", "/").strip()
    if not texto:
        raise ErroKG("informe o caminho do arquivo ou diretório")
    if texto.startswith("/"):
        return Path(texto).resolve(), None, None
    p = PurePosixPath(texto)
    if ".." in p.parts:
        raise ErroKG("o caminho não pode sair do workspace")
    return None, p.as_posix().strip("/"), p.parts[0] if p.parts else None


def _caminho_fonte(raiz, fonte):
    if not fontes.eh_local(fonte) or not fonte.get("caminho"):
        return None
    try:
        return fontes.resolver(raiz, fonte).resolve()
    except (OSError, RuntimeError, ValueError):
        return None


def _casa(raiz, fonte, absoluto, relativo, repo):
    caminho = _caminho_fonte(raiz, fonte)
    if caminho is None:
        return False
    if absoluto is not None:
        return caminho == absoluto or absoluto in caminho.parents
    if repo and fonte.get("repo") != repo:
        return False
    origem = PurePosixPath(fonte["caminho"].replace("\\", "/"))
    alvo = PurePosixPath(relativo)
    if str(alvo) == ".":
        return True
    return origem == alvo or alvo in origem.parents


def _prioridade(fonte, linhas):
    if linhas is None:
        return 0
    citadas = fonte.get("linhas")
    if not citadas:
        return 1
    if citadas[0] <= linhas[1] and linhas[0] <= citadas[1]:
        return 0
    return 2


def _fonte_atual(raiz, fonte):
    estado, novas = fontes.verificar(raiz, fonte)
    estado = {"ok": "confere"}.get(estado, estado)
    resultado = dict(fonte, estado=estado)
    if novas:
        resultado["linhasAtuais"] = novas
    return resultado


def consultar(raiz, caminho, linhas=None):
    """Retorna conhecimento citado pelo caminho, sem persistir o estado das fontes."""
    absoluto, relativo, primeiro = _normalizar(caminho)
    if isinstance(linhas, str):
        linhas = fontes.parse_linhas(linhas)
    elif linhas is not None:
        linhas = fontes.parse_linhas(linhas)

    grafo = armazenamento.carregar(raiz)
    docs = canvas.todos(raiz)
    repos = {f.get("repo") for item in [*grafo["nos"], *grafo["arestas"], *docs]
             for f in item.get("fontes", []) if f.get("repo")}
    repo = primeiro if relativo and primeiro in repos else None
    if repo:
        relativo = PurePosixPath(relativo).relative_to(repo).as_posix()

    candidatos = []
    agora = ciclo.agora_dt()
    itens = [("no", n) for n in grafo["nos"]] + [("aresta", a) for a in grafo["arestas"]]
    itens += [("canvas", d) for d in docs if d.get("estado") != "obsoleto"]
    for natureza, item in itens:
        if natureza != "canvas" and ciclo.status_efetivo(item, agora) == "obsoleto":
            continue
        fontes_casadas = [f for f in item.get("fontes", [])
                          if _casa(raiz, f, absoluto, relativo, repo)]
        if not fontes_casadas:
            continue
        prioridade = min(_prioridade(f, linhas) for f in fontes_casadas)
        candidatos.append((prioridade, natureza, item, fontes_casadas))

    candidatos.sort(key=lambda c: (c[0], c[1], c[2].get("id", "")))
    resultados = []
    total_fontes = 0
    for _, natureza, item, fontes_casadas in candidatos:
        if total_fontes >= FONTES_MAX:
            break
        fontes_saida = []
        for f in fontes_casadas:
            if total_fontes >= FONTES_MAX:
                break
            try:
                fontes_saida.append(_fonte_atual(raiz, f))
            except (OSError, ValueError):
                fontes_saida.append(dict(f, estado="indisponivel"))
            total_fontes += 1
        estados = {f["estado"] for f in fontes_saida}
        resultado = {
            "id": item["id"], "natureza": natureza, "titulo": item.get("titulo", ""),
            "status": item.get("estado") if natureza == "canvas" else ciclo.status_efetivo(item, agora),
            "fontes": fontes_saida,
        }
        if natureza == "no":
            resultado.update(tipo=item.get("tipo"), resumo=item.get("resumo", ""))
        if "movida" in estados:
            resultado["linhasAtuais"] = [f["linhasAtuais"] for f in fontes_saida if f.get("linhasAtuais")]
        if estados & {"alterada", "removida"}:
            resultado["confirmar"] = True
        resultados.append(resultado)
        if total_fontes >= FONTES_MAX:
            break
    return {"caminho": str(caminho), "linhas": linhas, "resultados": resultados,
            "semConhecimento": not resultados}


def _estado_sessao(sessao):
    base = Path(os.environ.get("XDG_RUNTIME_DIR") or tempfile.gettempdir())
    base.mkdir(parents=True, exist_ok=True)
    nome = hashlib.sha256(sessao.encode("utf-8")).hexdigest()[:24]
    return base / f"kg-sobre-arquivo-{nome}.json"


def hook(raiz, evento):
    """Formata contexto Claude Code e deduplica somente arquivos com conhecimento."""
    try:
        entrada = json.loads(evento)
        if not isinstance(entrada, dict):
            return ""
        ferramenta = entrada.get("tool_name")
        if ferramenta not in ("Read", "Edit", "Write"):
            return ""
        dados = entrada.get("tool_input") or {}
        caminho = dados.get("file_path") or dados.get("path")
        sessao = entrada.get("session_id")
        if not isinstance(caminho, str) or not caminho or not isinstance(sessao, str) or not sessao:
            return ""
        inicio = dados.get("offset")
        limite = dados.get("limit")
        intervalo = [inicio, inicio + limite - 1] if isinstance(inicio, int) and isinstance(limite, int) and limite > 0 else None
        resultado = consultar(raiz, caminho, intervalo)
        if resultado["semConhecimento"]:
            return ""

        estado = _estado_sessao(sessao)
        with estado.with_suffix(".lock").open("w") as trava:
            fcntl.flock(trava, fcntl.LOCK_EX)
            try:
                try:
                    vistos = json.loads(estado.read_text(encoding="utf-8"))
                except (OSError, ValueError):
                    vistos = []
                chave = str(Path(caminho).resolve())
                if chave in vistos:
                    return ""
                vistos = (vistos + [chave])[-500:]
                tmp = estado.with_suffix(".tmp")
                tmp.write_text(json.dumps(vistos), encoding="utf-8")
                os.chmod(tmp, 0o600)
                os.replace(tmp, estado)
            finally:
                fcntl.flock(trava, fcntl.LOCK_UN)

        linhas = [f"kg sobre {caminho}:"]
        for item in resultado["resultados"]:
            estado_item = " — confirme na fonte" if item.get("confirmar") else ""
            linhas.append(f"- {item['id']} [{item['status']}]{estado_item}: {item.get('resumo') or item['titulo']}")
            if len(linhas) >= 11:
                break
        linhas.append("Consulte kg_sobre_arquivo para ver fontes e linhas.")
        linhas = linhas[:12]
        return json.dumps({"hookSpecificOutput": {"hookEventName": entrada.get("hook_event_name") or
                                                   ("PreToolUse" if ferramenta in ("Edit", "Write") else "PostToolUse"),
                                                  "additionalContext": "\n".join(linhas)}},
                          ensure_ascii=False)
    except Exception:
        if os.environ.get("KG_DEBUG") == "1":
            import sys
            print("kg sobre --hook: falha ignorada", file=sys.stderr)
        return ""
