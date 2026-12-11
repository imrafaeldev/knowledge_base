"""Transação recuperável de vários arquivos de um projeto: staging, marcador de commit e recuperação determinística.

`rename` é atômico para um arquivo, não para um conjunto. Aqui o conjunto novo é gravado numa área de preparo, e o
ponto de commit é a troca atômica do marcador `.transacao/commit.json`:

- interrupção antes do marcador: nada foi publicado; o preparo é descartado (versão antiga integral);
- interrupção depois do marcador: a próxima leitura ou escrita termina as trocas (versão nova integral).

Leituras passam por `leitura()`, que recupera uma transação pendente antes de ler, então ninguém vê a mistura.
"""

from contextlib import contextmanager
import fcntl
import hashlib
import json
import os
from pathlib import Path
import secrets
import shutil

from . import ErroKG

PASTA = ".transacao"
TRAVA = ".normativo.lock"


def ponto(nome, indice=0):
    """Ponto de interrupção usado pelos testes de falha (substituído por eles; não faz nada em produção)."""


class Lote:
    """Escritas pendentes: caminho relativo → texto ou bytes (None remove)."""

    def __init__(self, base):
        self.base = base
        self.ops = {}
        self.ao_publicar = []

    def escrever(self, relativo, texto):
        self.ops[_relativo(self.base, relativo)] = texto

    def remover(self, relativo):
        self.ops[_relativo(self.base, relativo)] = None

    def ler(self, relativo):
        """Conteúdo como ficará depois do commit (None se não existir)."""
        r = _relativo(self.base, relativo)
        if r in self.ops:
            return self.ops[r]
        caminho = self.base / r
        return caminho.read_text(encoding="utf-8") if caminho.is_file() else None


def _relativo(base, relativo):
    p = Path(relativo)
    if p.is_absolute() or ".." in p.parts or not p.parts:
        raise ErroKG(f"caminho fora do projeto: {relativo}")
    destino = base / p
    # um link simbólico no meio do caminho não pode levar a escrita para fora dos dados do projeto
    existente = destino
    while not existente.exists() and existente != base:
        existente = existente.parent
    try:
        existente.resolve().relative_to(base.resolve())
    except (ValueError, OSError):
        raise ErroKG(f"caminho fora do projeto (link simbólico): {relativo}")
    return p.as_posix()


def _sincronizar_dir(caminho):
    fd = os.open(caminho, os.O_RDONLY)
    try:
        os.fsync(fd)
    finally:
        os.close(fd)


def _gravar(caminho, conteudo):
    dados = conteudo if isinstance(conteudo, bytes) else conteudo.encode("utf-8")
    with open(caminho, "wb") as f:
        f.write(dados)
        f.flush()
        os.fsync(f.fileno())


def _hash(caminho):
    return hashlib.sha256(caminho.read_bytes()).hexdigest()


def pendente(base):
    return (base / PASTA).is_dir() and any((base / PASTA).iterdir())


def recuperar(base):
    """Conclui uma transação com marcador de commit ou descarta o preparo sem marcador. Exige a trava exclusiva."""
    pasta = base / PASTA
    if not pasta.is_dir():
        return None
    marcador = pasta / "commit.json"
    resultado = None
    if marcador.is_file():
        _aplicar(base, json.loads(marcador.read_text(encoding="utf-8")))
        resultado = "concluida"
    elif any(pasta.iterdir()):
        resultado = "descartada"
    shutil.rmtree(pasta, ignore_errors=True)
    return resultado


def _aplicar(base, plano):
    preparo = base / PASTA / plano["id"]
    tocados = set()
    for i, op in enumerate(plano["ops"]):
        ponto("durante-aplicacao", i)
        destino = base / op["destino"]
        if op.get("remover"):
            if destino.is_file():
                destino.unlink()
                tocados.add(destino.parent)
            continue
        origem = preparo / op["preparo"]
        if origem.is_file():
            destino.parent.mkdir(parents=True, exist_ok=True)
            os.replace(origem, destino)
            tocados.add(destino.parent)
        elif not destino.is_file() or _hash(destino) != op["sha256"]:
            raise ErroKG(f"transação irrecuperável: {op['destino']} não tem preparo nem o conteúdo esperado; "
                         f"preserve {base / PASTA} e restaure pelo git")
    for d in tocados:
        _sincronizar_dir(d)


def _publicar(base, lote):
    pasta = base / PASTA
    ident = secrets.token_hex(6)
    preparo = pasta / ident
    preparo.mkdir(parents=True)
    ops = []
    for i, (relativo, texto) in enumerate(sorted(lote.ops.items())):
        if texto is None:
            ops.append({"destino": relativo, "remover": True})
            continue
        arquivo = preparo / str(i)
        _gravar(arquivo, texto)
        ops.append({"destino": relativo, "preparo": str(i), "sha256": _hash(arquivo)})
    plano = {"id": ident, "ops": ops}
    ponto("apos-preparo")
    _gravar(pasta / "commit.tmp", json.dumps(plano, ensure_ascii=False))
    _sincronizar_dir(preparo)
    os.replace(pasta / "commit.tmp", pasta / "commit.json")  # ponto de commit
    _sincronizar_dir(pasta)
    ponto("apos-commit")
    _aplicar(base, plano)
    shutil.rmtree(pasta, ignore_errors=True)


@contextmanager
def _trava(base, modo):
    base.mkdir(parents=True, exist_ok=True)
    with open(base / TRAVA, "a") as t:
        fcntl.flock(t, modo)
        try:
            yield t
        finally:
            fcntl.flock(t, fcntl.LOCK_UN)


@contextmanager
def transacao(base):
    """Trava exclusiva, recupera o que ficou pendente e publica o lote ao sair sem exceção."""
    base = Path(base)
    with _trava(base, fcntl.LOCK_EX):
        recuperar(base)
        lote = Lote(base)
        yield lote
        if lote.ops:
            try:
                _publicar(base, lote)
            except Exception:
                # falha comum (disco, permissão) antes do commit: descarta o preparo; depois dele, a recuperação conclui
                if not (base / PASTA / "commit.json").is_file():
                    shutil.rmtree(base / PASTA, ignore_errors=True)
                raise


@contextmanager
def leitura(base):
    """Trava compartilhada sobre um estado íntegro (recupera antes, com trava exclusiva, se preciso)."""
    base = Path(base)
    # projeto sem dado normativo nenhum: não há o que travar, e uma leitura não deve criar arquivos nele
    if not any((base / x).exists() for x in ("changes", "specs", "normativo", "importacao", PASTA)):
        yield
        return
    with open(base / TRAVA, "a") as t:
        try:
            while True:
                fcntl.flock(t, fcntl.LOCK_SH)
                if not pendente(base):
                    break
                fcntl.flock(t, fcntl.LOCK_UN)
                fcntl.flock(t, fcntl.LOCK_EX)
                recuperar(base)
                fcntl.flock(t, fcntl.LOCK_UN)
            yield
        finally:
            fcntl.flock(t, fcntl.LOCK_UN)
