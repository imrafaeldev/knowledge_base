"""Fontes rastreáveis: resolução de caminho, hash por arquivo ou bloco e verificação."""

import hashlib
from pathlib import Path
import re
import subprocess

from . import ErroKG
from .ciclo import agora_iso
from .segredos import eh_arquivo_env

TIPOS = ("codigo", "doc", "pesquisa", "conversa")
_LINHAS = re.compile(r"^(\d+)(?:-(\d+))?$")


def parse_linhas(valor):
    if valor is None or valor == "":
        return None
    if isinstance(valor, (list, tuple)):
        ini, fim = int(valor[0]), int(valor[-1])
    else:
        m = _LINHAS.match(str(valor).strip())
        if not m:
            raise ErroKG(f"linhas inválidas: {valor!r} (use N ou N-M)")
        ini = int(m.group(1))
        fim = int(m.group(2) or ini)
    if ini < 1 or fim < ini:
        raise ErroKG(f"linhas inválidas: {valor!r}")
    return [ini, fim]


def parse_fonte_texto(texto):
    """Converte a notação curta da CLI em fonte.

    codigo:<repo>:<caminho>[:N-M] | doc:<caminho-ou-url>[:N-M] | pesquisa:<url-ou-ref> | conversa:<ref>
    """
    tipo, _, resto = texto.partition(":")
    if tipo not in TIPOS or not resto:
        raise ErroKG(f"fonte inválida: {texto!r} (tipos: {', '.join(TIPOS)})")
    if tipo == "codigo":
        partes = resto.split(":")
        if len(partes) < 2:
            raise ErroKG("fonte de código exige codigo:<repo>:<caminho>[:linhas]")
        fonte = {"tipo": "codigo", "repo": partes[0]}
        if len(partes) >= 3 and _LINHAS.match(partes[-1]):
            fonte["linhas"] = partes[-1]
            partes = partes[:-1]
        fonte["caminho"] = ":".join(partes[1:])
        return fonte
    if tipo == "doc":
        if re.match(r"https?://", resto):
            return {"tipo": "doc", "url": resto}
        caminho, _, linhas = resto.rpartition(":")
        if caminho and _LINHAS.match(linhas):
            return {"tipo": "doc", "caminho": caminho, "linhas": linhas}
        return {"tipo": "doc", "caminho": resto}
    if tipo == "pesquisa":
        if re.match(r"https?://", resto):
            return {"tipo": "pesquisa", "url": resto}
        return {"tipo": "pesquisa", "referencia": resto}
    return {"tipo": "conversa", "referencia": resto}


def eh_local(fonte):
    return fonte["tipo"] == "codigo" or (fonte["tipo"] == "doc" and "caminho" in fonte)


def dir_repo(raiz, fonte):
    if fonte["tipo"] == "doc" or fonte.get("repo") in (None, "workspace"):
        return raiz
    legado = raiz / "enginex-projects" / fonte["repo"]
    if legado.is_dir():
        return legado
    # shortcut: repo fora do layout enginex-projects (ex.: submódulos na raiz, como no CRM)
    return raiz / fonte["repo"]


def resolver(raiz, fonte):
    caminho = dir_repo(raiz, fonte) / fonte["caminho"]
    # Fontes históricas da própria ferramenta foram movidas junto com ela.
    if not caminho.exists() and (fonte.get("repo") == "workspace" or fonte["tipo"] == "doc"):
        relativo = Path(fonte["caminho"])
        if relativo.parts[:2] in (("scripts", "kglib"), ("knowledge", "viewer")) or str(relativo) in ("scripts/kg.py", "knowledge/schema.json"):
            return Path(__file__).resolve().parents[2] / relativo
    return caminho


def _normalizar_linha(linha):
    return " ".join(linha.split())


def _hash_texto(texto):
    return "sha256:" + hashlib.sha256(texto.encode("utf-8")).hexdigest()


def _ler_linhas(caminho):
    return caminho.read_text(encoding="utf-8", errors="replace").splitlines()


def calcular_hash(caminho, linhas=None):
    if linhas is None:
        return "sha256:" + hashlib.sha256(caminho.read_bytes()).hexdigest()
    todas = _ler_linhas(caminho)
    ini, fim = linhas
    if fim > len(todas):
        return None
    return _hash_bloco(todas[ini - 1:fim])


def _hash_bloco(linhas):
    return _hash_texto("\n".join(_normalizar_linha(l) for l in linhas))


def hash_bloco(linhas):
    """Hash de um bloco de linhas já lidas, igual ao de uma fonte com `linhas` (espaços normalizados)."""
    return _hash_bloco(linhas)


def commit_head(diretorio):
    if not (diretorio / ".git").exists():
        return None
    try:
        r = subprocess.run(
            ["git", "-C", str(diretorio), "rev-parse", "HEAD"],
            capture_output=True, text=True, timeout=10,
        )
    except (OSError, subprocess.TimeoutExpired):
        return None
    return r.stdout.strip() if r.returncode == 0 else None


def estado_git(diretorio, caminho):
    """Estado do arquivo no git do repositório: None (commitado, ou fora de um repositório git), "nao-commitado"
    (mudanças não commitadas ou não rastreado, inclusive num repositório ainda sem commits) ou "ignorado"."""
    if not (diretorio / ".git").exists():
        return None
    try:
        relativo = caminho.resolve().relative_to(diretorio.resolve())
    except ValueError:
        return None  # arquivo fora do repositório (ex.: fontes históricas da própria ferramenta)
    try:
        r = subprocess.run(
            ["git", "-C", str(diretorio), "status", "--porcelain", "--ignored", "--untracked-files=all", "--",
             str(relativo)],
            capture_output=True, text=True, timeout=10,
        )
    except (OSError, subprocess.TimeoutExpired):
        return None
    saida = r.stdout.strip() if r.returncode == 0 else ""
    if not saida:
        return None
    return "ignorado" if saida.startswith("!!") else "nao-commitado"


def nao_commitado(diretorio, caminho):
    """True quando o arquivo tem mudanças não commitadas ou não está rastreado (ignorado pelo git não conta)."""
    return estado_git(diretorio, caminho) == "nao-commitado"


def rotulo(fonte):
    return f"{fonte.get('repo', 'workspace')}:{fonte.get('caminho', '')}"


def avisos_nao_commitado(item_fontes, raiz=None):
    """Avisos das fontes apoiadas em código não commitado (o fato pode não chegar ao repositório).

    Com `raiz`, também avisa (sem gravar nada) das fontes `codigo` em arquivo ignorado pelo git, que nunca será
    commitado e por isso não recebe `naoCommitado`."""
    avisos = []
    for f in item_fontes or []:
        if f.get("naoCommitado"):
            avisos.append(f"fonte em código não commitado: {rotulo(f)} — o fato se apoia em código que pode não chegar "
                          "ao repositório; commite e rode 'kg verificar-fontes'")
        elif raiz is not None and f.get("tipo") == "codigo" and f.get("caminho"):
            if estado_git(dir_repo(raiz, f), resolver(raiz, f)) == "ignorado":
                avisos.append(f"fonte ignorada pelo git: {rotulo(f)} — o arquivo não vai para o repositório; "
                              "prefira citar código versionado")
    return avisos


def confirmar_commit(raiz, fonte):
    """Fonte marcada `naoCommitado` cujo arquivo já está commitado: remove a marcação e atualiza o `commit`.

    Só chame depois de conferir que o conteúdo (hash) não mudou. Devolve True quando a fonte mudou."""
    if not fonte.get("naoCommitado"):
        return False
    diretorio = dir_repo(raiz, fonte)
    estado = estado_git(diretorio, resolver(raiz, fonte))
    if estado == "nao-commitado":
        return False
    fonte.pop("naoCommitado", None)
    if estado == "ignorado":
        return False  # passou a ser ignorado: não é "commitado depois"; a marcação sai, o commit não muda
    commit = commit_head(diretorio)
    if commit:
        fonte["commit"] = commit
    return True


def normalizar(raiz, fonte):
    """Valida a fonte, completa hash/commit/data e devolve a versão canônica.

    Fonte `codigo` de um repositório git cujo arquivo não está commitado recebe `naoCommitado: true`."""
    if not isinstance(fonte, dict) or fonte.get("tipo") not in TIPOS:
        raise ErroKG(f"fonte inválida: {fonte!r} (tipos: {', '.join(TIPOS)})")
    f = {k: v for k, v in fonte.items() if v not in (None, "") and k != "naoCommitado"}
    tipo = f["tipo"]
    if tipo == "codigo" and not (f.get("repo") and f.get("caminho")):
        raise ErroKG("fonte de código exige 'repo' e 'caminho'")
    if tipo == "doc" and not (f.get("caminho") or f.get("url")):
        raise ErroKG("fonte de documento exige 'caminho' ou 'url'")
    if tipo == "pesquisa" and not (f.get("url") or f.get("referencia")):
        raise ErroKG("fonte de pesquisa exige 'url' ou 'referencia'")
    if tipo == "conversa" and not f.get("referencia"):
        raise ErroKG("fonte de conversa exige 'referencia'")
    if tipo in ("pesquisa", "conversa"):
        f.setdefault("em", agora_iso())
        return f

    if "linhas" in f:
        f["linhas"] = parse_linhas(f["linhas"])
    if eh_local(f):
        if eh_arquivo_env(f["caminho"]):
            raise ErroKG(f"fontes em arquivos .env são proibidas: {f['caminho']}")
        caminho = resolver(raiz, f)
        try:
            caminho.resolve().relative_to(raiz.resolve())
        except ValueError:
            raise ErroKG(f"fonte fora do workspace: {caminho}")
        if not caminho.is_file():
            raise ErroKG(f"fonte não encontrada: {caminho}")
        h = calcular_hash(caminho, f.get("linhas"))
        if h is None:
            raise ErroKG(f"linhas {f['linhas']} além do fim de {caminho}")
        f["hash"] = h
        commit = commit_head(dir_repo(raiz, f))
        if commit:
            f["commit"] = commit
        else:
            f.pop("commit", None)
        # vale também num repositório ainda sem commits (sem HEAD): tudo nele está por commitar
        if tipo == "codigo" and nao_commitado(dir_repo(raiz, f), caminho):
            f["naoCommitado"] = True
    return f


def chave(fonte):
    return (
        fonte["tipo"], fonte.get("repo"), fonte.get("caminho"),
        tuple(fonte["linhas"]) if fonte.get("linhas") else None,
        fonte.get("url"), fonte.get("referencia"),
    )


def mesclar(existentes, novas):
    """Acrescenta fontes sem duplicar; uma fonte repetida substitui a anterior (hash novo)."""
    resultado = list(existentes)
    for nova in novas:
        k = chave(nova)
        for i, atual in enumerate(resultado):
            if chave(atual) == k:
                resultado[i] = nova
                break
        else:
            resultado.append(nova)
    return resultado


def verificar(raiz, fonte):
    """Compara a fonte com o disco.

    Retorna (estado, novas_linhas) com estado em: ok, movida, alterada, removida,
    indisponivel, nao-local.
    """
    if not eh_local(fonte):
        return "nao-local", None
    if fonte["tipo"] == "codigo" and fonte.get("repo") != "workspace":
        if not dir_repo(raiz, fonte).is_dir():
            return "indisponivel", None
    caminho = resolver(raiz, fonte)
    if not caminho.is_file():
        return "removida", None
    linhas = fonte.get("linhas")
    if linhas is None:
        return ("ok" if calcular_hash(caminho) == fonte.get("hash") else "alterada"), None
    if calcular_hash(caminho, linhas) == fonte.get("hash"):
        return "ok", None
    todas = _ler_linhas(caminho)
    tamanho = linhas[1] - linhas[0] + 1
    for ini in range(0, len(todas) - tamanho + 1):
        if _hash_bloco(todas[ini:ini + tamanho]) == fonte.get("hash"):
            return "movida", [ini + 1, ini + tamanho]
    return "alterada", None


def repos(item):
    return {f["repo"] for f in item.get("fontes", []) if f.get("repo")}
