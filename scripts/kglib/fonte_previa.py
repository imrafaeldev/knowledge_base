"""Prévia e estado das fontes para o visualizador (spec visualizador, "Trecho e estado das fontes").

A rota só lê o que já foi citado: o cliente pede item + índice, nunca um caminho. O estado é calculado na hora
(`fontes.verificar`), sem gravar nada; segredos vêm mascarados com o mesmo detector da escrita; o caminho resolvido
tem que ficar no workspace (ou no redirecionamento legado da própria ferramenta), como na gravação.
"""

import json
import os
from pathlib import Path
import re
import subprocess
from urllib.parse import quote

from . import ErroKG
from . import fontes, segredos

CONTEXTO = 5
MAX_LINHAS = 200
MAX_BYTES = 64 * 1024
MASCARA = "••••"
EDITORES = ("vscode", "cursor", "idea", "nenhum")
_REMOTO = re.compile(r"(?:git@|https://)(github|gitlab)\.com[:/]([^/]+)/([^/]+?)(?:\.git)?$")


def _item(dir_dados, item_id, indice):
    """(natureza, fonte) citada no item; o cliente não envia caminho, então não há leitura arbitrária."""
    if not item_id or indice is None:
        raise ErroKG("informe 'item' (id de nó, aresta ou canvas) e 'indice' da fonte nele")
    try:
        i = int(indice)
    except (TypeError, ValueError):
        raise ErroKG(f"índice de fonte inválido: {indice!r}")
    caminho_grafo = dir_dados / "graph.json"
    grafo = json.loads(caminho_grafo.read_text(encoding="utf-8")) if caminho_grafo.is_file() else {"nos": [], "arestas": []}
    for colecao in ("nos", "arestas"):
        for it in grafo.get(colecao, []):
            if it.get("id") == item_id:
                fs = it.get("fontes") or []
                if not 0 <= i < len(fs):
                    raise ErroKG(f"o item {item_id!r} tem {len(fs)} fontes; não há fonte de índice {i}")
                return colecao[:-1], fs[i]
    caminho = dir_dados / "canvas" / f"{item_id}.json"
    if caminho.is_file():
        fs = json.loads(caminho.read_text(encoding="utf-8")).get("fontes") or []
        if not 0 <= i < len(fs):
            raise ErroKG(f"o canvas {item_id!r} tem {len(fs)} fontes; não há fonte de índice {i}")
        return "canvas", fs[i]
    raise ErroKG(f"item não encontrado: {item_id!r}")


def _contido(raiz, caminho):
    """O caminho resolvido fica no workspace ou no redirecionamento legado da própria ferramenta (como ao gravar)."""
    alvo = caminho.resolve()
    for base in (raiz.resolve(), Path(fontes.__file__).resolve().parents[2]):
        try:
            alvo.relative_to(base)
            return True
        except ValueError:
            continue
    return False


def _mascarar_linha(linha):
    for _, padrao in segredos.PADROES:
        linha = padrao.sub(MASCARA, linha)
    m = segredos._ATRIBUICAO.search(linha)
    if m and segredos._atribuicao_suspeita(m.group(0)):
        linha = linha[:m.start(2)] + MASCARA + linha[m.end(2):]
    return linha


def _mascarar(linhas):
    """Mascara o que o detector identifica: padrões e atribuições por linha; bloco .env no trecho inteiro."""
    saida = [_mascarar_linha(l) for l in linhas]
    if len(segredos._LINHA_ENV.findall("\n".join(linhas))) >= 3:
        saida = [re.sub(r"^(\s*(?:export\s+)?[A-Z][A-Z0-9_]{2,}=)\S+", r"\g<1>" + MASCARA, l) for l in saida]
    return saida


def trecho(caminho, linhas):
    """Linhas citadas ± CONTEXTO, limitadas a MAX_LINHAS e MAX_BYTES, numeradas e mascaradas."""
    todas = caminho.read_text(encoding="utf-8", errors="replace").splitlines()
    ini = max(1, (linhas[0] if linhas else 1) - CONTEXTO)
    fim = min(len(todas), (linhas[1] if linhas else len(todas)) + CONTEXTO)
    if fim - ini + 1 > MAX_LINHAS:
        fim = ini + MAX_LINHAS - 1
    textos = _mascarar(todas[ini - 1:fim])
    recorte, total = [], 0
    for n, texto in zip(range(ini, fim + 1), textos):
        if total + len(texto) > MAX_BYTES:
            recorte.append({"n": n, "texto": texto[:MAX_BYTES - total]})
            break
        total += len(texto)
        recorte.append({"n": n, "texto": texto})
    return recorte


def _url_editor(editor, caminho, linha):
    absoluto = quote(str(caminho.resolve()))
    if editor == "idea":
        return f"idea://open?file={absoluto}&line={linha}"
    return f"{editor}://file/{absoluto}:{linha}"


def _url_remoto(diretorio, fonte):
    """Link permanente no commit gravado; só para repositórios com remoto GitHub ou GitLab."""
    if not (diretorio / ".git").exists():
        return None
    try:
        r = subprocess.run(["git", "-C", str(diretorio), "remote", "get-url", "origin"],
                           capture_output=True, text=True, timeout=10)
    except (OSError, subprocess.TimeoutExpired):
        return None
    m = _REMOTO.match(r.stdout.strip() if r.returncode == 0 else "")
    commit = fonte.get("commit") or fontes.commit_head(diretorio)
    if not m or not commit:
        return None
    host, dono, repo = m.groups()
    linhas = fonte.get("linhas")
    ancora = f"#L{linhas[0]}-L{linhas[1]}" if linhas else ""
    sep = "/-/blob/" if host == "gitlab" else "/blob/"
    return f"https://{host}.com/{dono}/{repo}{sep}{commit}/{fonte['caminho']}{ancora}"


def previa(raiz, dir_dados, item_id, indice, editor=None):
    """Resposta da rota `/fonte.json`: fonte, estado atual, trecho mascarado e links de editor e remoto."""
    natureza, fonte = _item(dir_dados, item_id, indice)
    estado, novas = fontes.verificar(raiz, fonte)
    resp = {"item": item_id, "natureza": natureza, "indice": int(indice), "fonte": fonte,
            "estado": "confere" if estado == "ok" else estado}
    if novas:
        resp["linhasAtuais"] = novas
    if not fontes.eh_local(fonte):
        return resp
    diretorio = fontes.dir_repo(raiz, fonte)
    caminho = fontes.resolver(raiz, fonte)
    if not _contido(raiz, caminho):
        raise ErroKG(f"caminho da fonte fora do workspace (recusado): {fontes.rotulo(fonte)}")
    remoto = _url_remoto(diretorio, fonte)
    if remoto:
        resp["remoto"] = remoto
    if not caminho.is_file():
        return resp  # removida/indisponivel: sem trecho (o estado já diz o motivo)
    base = novas if estado == "movida" and novas else fonte.get("linhas")
    resp["trecho"] = trecho(caminho, base)
    ed = (editor or os.environ.get("KG_EDITOR") or "vscode").lower()
    if ed not in EDITORES:
        raise ErroKG(f"KG_EDITOR desconhecido: {ed!r} (use {' | '.join(EDITORES)})")
    if ed != "nenhum":
        resp["editor"] = _url_editor(ed, caminho, (base or [1])[0])
    return resp
