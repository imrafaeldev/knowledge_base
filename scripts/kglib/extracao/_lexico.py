"""Apoio léxico dos extratores: máscara de comentários e textos, posição → linha e varredura de arquivos.

A máscara troca o conteúdo de comentários por espaços e o de literais de texto por `x`, preservando o tamanho e as
quebras de linha. Assim as expressões regulares procuram estrutura (chamadas, chaves) no texto mascarado sem tropeçar
em `{` dentro de um texto, e o valor de um literal é lido do texto original na mesma posição.
"""

import bisect
import os
from pathlib import Path
import re

# Varredura linear: acha o próximo início de comentário/literal e pula direto ao fim com `find`/`match` ancorado.
# Um `/*`, aspas ou `$tag$` sem fechamento mascaram até o fim (do arquivo, ou da linha para aspas Go), sem retrocesso.
_INICIO_GO = re.compile(r'//|/\*|["`\']')
_INICIO_SQL = re.compile(r"--|/\*|'|\$[A-Za-z_]*\$")
_CORPO_ASPAS = {'"': re.compile(r'(?:\\.|[^"\\\n])*'), "'": re.compile(r"(?:\\.|[^'\\\n])*")}
_NAO_QUEBRA = re.compile(r"[^\n]")


def _comentario(t):
    return _NAO_QUEBRA.sub(" ", t)


def _literal(t, abre, fechado):
    """Mantém os delimitadores e troca o conteúdo por `x` (as quebras de linha ficam)."""
    fim = len(t) - (len(abre) if fechado else 0)
    return abre + _NAO_QUEBRA.sub("x", t[len(abre):fim]) + (t[fim:] if fechado else "")


def mascarar_go(texto):
    saida, i, n = [], 0, len(texto)
    while True:
        m = _INICIO_GO.search(texto, i)
        if not m:
            saida.append(texto[i:])
            return "".join(saida)
        ini, tok = m.start(), m.group()
        saida.append(texto[i:ini])
        if tok == "//":
            fim = texto.find("\n", ini)
            fim = n if fim < 0 else fim
            saida.append(_comentario(texto[ini:fim]))
        elif tok == "/*":
            fim = texto.find("*/", ini + 2)
            fim = n if fim < 0 else fim + 2
            saida.append(_comentario(texto[ini:fim]))
        elif tok == "`":
            fim = texto.find("`", ini + 1)
            fechado = fim >= 0
            fim = fim + 1 if fechado else n
            saida.append(_literal(texto[ini:fim], "`", fechado))
        else:
            corpo = _CORPO_ASPAS[tok].match(texto, ini + 1).end()
            fechado = corpo < n and texto[corpo] == tok
            fim = corpo + 1 if fechado else corpo
            saida.append(_literal(texto[ini:fim], tok, fechado))
        i = fim


def mascarar_sql(texto):
    saida, i, n = [], 0, len(texto)
    while True:
        m = _INICIO_SQL.search(texto, i)
        if not m:
            saida.append(texto[i:])
            return "".join(saida)
        ini, tok = m.start(), m.group()
        saida.append(texto[i:ini])
        if tok == "--":
            fim = texto.find("\n", ini)
            fim = n if fim < 0 else fim
            saida.append(_comentario(texto[ini:fim]))
        elif tok == "/*":
            fim = texto.find("*/", ini + 2)
            fim = n if fim < 0 else fim + 2
            saida.append(_comentario(texto[ini:fim]))
        elif tok == "'":
            j = ini + 1
            while True:  # '' é aspas escapada
                j = texto.find("'", j)
                if j < 0 or j + 1 >= n or texto[j + 1] != "'":
                    break
                j += 2
            fechado = j >= 0
            fim = j + 1 if fechado else n
            saida.append(_literal(texto[ini:fim], "'", fechado))
        else:  # $tag$ ... $tag$
            j = texto.find(tok, ini + len(tok))
            fechado = j >= 0
            fim = j + len(tok) if fechado else n
            saida.append(_literal(texto[ini:fim], tok, fechado))
        i = fim


class Fonte:
    """Texto original, texto mascarado e conversão de posição em linha (1-based)."""

    def __init__(self, texto, mascara):
        self.texto = texto
        self.mascara = mascara
        self.inicios = [0] + [m.end() for m in re.finditer("\n", texto)]
        self.linhas = texto.splitlines()

    def linha(self, pos):
        return bisect.bisect_right(self.inicios, pos)

    def trecho(self, linha, maximo=120):
        t = self.linhas[linha - 1].strip() if 0 < linha <= len(self.linhas) else ""
        return t if len(t) <= maximo else t[: maximo - 1] + "…"


def ler(caminho, mascarar, cache=None):
    chave = (str(caminho), mascarar.__name__)
    if cache is not None and chave in cache:
        return cache[chave]
    texto = Path(caminho).read_text(encoding="utf-8", errors="replace")
    fonte = Fonte(texto, mascarar(texto))
    if cache is not None:
        cache[chave] = fonte
    return fonte


# ------------------------------------------------------------------ literais e argumentos

def literal_em(fonte, pos):
    """Se há um literal de texto Go começando em `pos` (após espaços), devolve (valor, inicio, fim); senão None."""
    m = fonte.mascara
    i = pular_espacos(m, pos)
    if i >= len(m) or m[i] not in "\"`":
        return None
    fim = m.find(m[i], i + 1)
    if fim < 0:
        return None
    valor = fonte.texto[i + 1:fim]
    if m[i] == '"':
        valor = valor.replace('\\"', '"').replace("\\\\", "\\")
    return valor, i, fim + 1


def pular_espacos(m, i):
    while i < len(m) and m[i] in " \t\r\n":
        i += 1
    return i


_ABRE, _FECHA = "([{", ")]}"


def argumentos(m, pos):
    """Divide os argumentos de uma chamada cujo `(` termina em `pos`. Devolve ([(inicio, fim)], fim_da_chamada)."""
    args, prof, ini, i = [], 0, pos, pos
    while i < len(m):
        c = m[i]
        if c in _ABRE:
            prof += 1
        elif c in _FECHA:
            if prof == 0:
                if m[ini:i].strip():
                    args.append((ini, i))
                return args, i + 1
            prof -= 1
        elif c == "," and prof == 0:
            args.append((ini, i))
            ini = i + 1
        i += 1
    return args, len(m)


def cadeia_antes(m, pos):
    """Segmentos da cadeia que termina no `.` em `pos` (ex.: `r.With(x).Post` → ['r', 'With()']), do início ao fim."""
    segs, i = [], pos
    while True:
        j = i - 1
        while j >= 0 and m[j] in " \t\r\n":
            j -= 1
        chamada = False
        if j >= 0 and m[j] == ")":
            prof = 0
            while j >= 0:
                if m[j] == ")":
                    prof += 1
                elif m[j] == "(":
                    prof -= 1
                    if prof == 0:
                        break
                j -= 1
            j -= 1
            chamada = True
        k = j
        while k >= 0 and (m[k].isalnum() or m[k] == "_"):
            k -= 1
        nome = m[k + 1:j + 1]
        segs.append(nome + ("()" if chamada else ""))
        i = k + 1
        j = i - 1
        while j >= 0 and m[j] in " \t\r\n":
            j -= 1
        if nome and j >= 0 and m[j] == ".":
            i = j
            continue
        break
    segs.reverse()
    return segs


# ------------------------------------------------------------------ arquivos e padrões

def _regex_glob(padrao):
    partes, i = [], 0
    while i < len(padrao):
        if padrao.startswith("**/", i):
            partes.append("(?:.*/)?")
            i += 3
        elif padrao.startswith("**", i):
            partes.append(".*")
            i += 2
        elif padrao[i] == "*":
            partes.append("[^/]*")
            i += 1
        elif padrao[i] == "?":
            partes.append("[^/]")
            i += 1
        else:
            partes.append(re.escape(padrao[i]))
            i += 1
    return re.compile("".join(partes) + r"\Z")


_CACHE_GLOB = {}


def casa_inteiro(texto, padrao):
    """Glob sobre o texto inteiro (`*` não atravessa `/`, `**` atravessa), como em `ignorarRotas`."""
    rx = _CACHE_GLOB.get(padrao)
    if rx is None:
        rx = _CACHE_GLOB[padrao] = _regex_glob(padrao)
    return bool(rx.match(texto))


def casa(relativo, padrao):
    """`dir/` casa um diretório (pelo nome ou pelo caminho, se tiver `/`); sem `/`, casa o nome do arquivo; com `/`,
    o caminho relativo inteiro (`**/` = qualquer profundidade)."""
    rx = _CACHE_GLOB.get(padrao.rstrip("/"))
    if rx is None:
        rx = _CACHE_GLOB[padrao.rstrip("/")] = _regex_glob(padrao.rstrip("/"))
    partes = relativo.split("/")
    if padrao.endswith("/"):
        com_barra = "/" in padrao.rstrip("/")
        for n in range(1, len(partes)):
            alvo = "/".join(partes[:n]) if com_barra else partes[n - 1]
            if rx.match(alvo):
                return True
        return False
    if "/" not in padrao:
        return bool(rx.match(partes[-1]))
    return bool(rx.match(relativo))


def arquivos(repo_dir, extensoes, ignorar, incluir=None):
    """Arquivos do repositório (caminho relativo POSIX, ordenados) com a extensão pedida, fora do que `ignorar` casa."""
    repo_dir = Path(repo_dir)
    saida = []
    for atual, dirs, nomes in os.walk(repo_dir):
        rel_dir = Path(atual).relative_to(repo_dir).as_posix()
        rel_dir = "" if rel_dir == "." else rel_dir + "/"
        dirs[:] = sorted(d for d in dirs if not any(casa(f"{rel_dir}{d}/x", p) for p in ignorar if p.endswith("/")))
        for nome in nomes:
            if not nome.endswith(extensoes):
                continue
            rel = rel_dir + nome
            if any(casa(rel, p) for p in ignorar):
                continue
            if incluir is not None and not any(casa(rel, p) for p in incluir):
                continue
            saida.append(rel)
    return sorted(saida)
