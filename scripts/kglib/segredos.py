"""Detecção de segredos: nada é gravado sem a confirmação explícita do cliente, item a item.

A detecção é uma trava de segurança, não uma proibição: o agente pergunta ao cliente (sem ecoar o valor) e só então
repete a chamada com `segredo_confirmado` (CLI: `--segredo-confirmado`), que vale só para aquela chamada.
"""

from contextlib import contextmanager
from contextvars import ContextVar
from pathlib import PurePosixPath
import re

from . import ErroKG

PADROES = [
    ("chave privada", re.compile(r"-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----")),
    ("token GitHub", re.compile(r"\b(?:gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,})")),
    ("chave AWS", re.compile(r"\b(?:AKIA|ASIA)[0-9A-Z]{16}\b")),
    ("chave de API (sk-)", re.compile(r"\bsk-(?:[A-Za-z0-9_-]{2,}-)?[A-Za-z0-9]{24,}")),
    ("token Slack", re.compile(r"\bxox[abposr]-[A-Za-z0-9-]{10,}")),
    ("JWT", re.compile(r"\beyJ[A-Za-z0-9_-]{10,}\.eyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}")),
]

_ATRIBUICAO = re.compile(
    r"(?i)(?<![a-z])(senha|password|passwd|pwd|secret|segredo|token|api[_-]?key|client[_-]?secret)"
    r"\b[\"']?\s*[:=]\s*[\"']?([^\s\"'`,;)}\]]+)"
)
_PALAVRAS_TIPO = {
    "string", "str", "number", "int", "integer", "bool", "boolean", "true", "false",
    "null", "none", "nil", "required", "optional", "obrigatorio", "obrigatória", "obrigatoria",
    "env", "string[]", "bytes", "uuid", "redacted", "omitido", "xxx", "***", "<redacted>",
}
_LINHA_ENV = re.compile(r"^\s*(?:export\s+)?[A-Z][A-Z0-9_]{2,}=\S+", re.M)


def _atribuicao_suspeita(texto):
    for m in _ATRIBUICAO.finditer(texto):
        valor = m.group(2)
        if len(valor) < 8 or valor.lower() in _PALAVRAS_TIPO:
            continue
        if valor[0] in "<$%{[(" or valor.startswith("os.") or "process.env" in valor:
            continue
        if re.fullmatch(r"[A-Z_]+", valor) or re.fullmatch(r"[a-z]+(?:[A-Z][a-z0-9]*)+\(?", valor):
            # nome de variável/constante ou identificador, não um literal de segredo
            continue
        return True
    return False


def detectar(texto):
    """Retorna o tipo do segredo encontrado em `texto`, ou None."""
    for nome, padrao in PADROES:
        if padrao.search(texto):
            return nome
    if _atribuicao_suspeita(texto):
        return "atribuição de credencial com valor literal"
    if len(_LINHA_ENV.findall(texto)) >= 3:
        return "conteúdo semelhante a arquivo .env"
    return None


def _textos(valor, caminho):
    if isinstance(valor, str):
        yield caminho, valor
    elif isinstance(valor, dict):
        for k, v in valor.items():
            if k in ("hash", "commit"):
                continue
            yield from _textos(v, f"{caminho}.{k}" if caminho else k)
    elif isinstance(valor, list):
        for i, v in enumerate(valor):
            yield from _textos(v, f"{caminho}[{i}]")


def varrer(item):
    """Lista (campo, tipo) de possíveis segredos, sem expor o valor."""
    achados = []
    for campo, texto in _textos(item, ""):
        tipo = detectar(texto)
        if tipo:
            achados.append((campo, tipo))
    return achados


_CONFIRMADO = ContextVar("kg_segredo_confirmado", default=False)


@contextmanager
def confirmacao(confirmado):
    """Dentro do bloco, segredos já confirmados pelo cliente não são recusados (só vale para esta chamada)."""
    token = _CONFIRMADO.set(bool(confirmado))
    try:
        yield
    finally:
        _CONFIRMADO.reset(token)


def confirmado():
    return _CONFIRMADO.get()


def exigir_sem_segredos(item, rotulo):
    if confirmado():
        return
    achados = varrer(item)
    if achados:
        detalhes = "; ".join(f"campo '{c}': {t}" for c, t in achados)
        raise ErroKG(
            f"{rotulo}: possível segredo detectado ({detalhes}). "
            "Nada foi gravado. Antes de salvar, pergunte ao cliente (sem repetir o valor) se quer guardar este segredo neste "
            "destino, avisando se o kg é versionado, compartilhado ou sincronizado e que o valor pode permanecer em histórico, "
            "diffs e backups mesmo depois de removido. Com um sim claro, repita a chamada com segredo_confirmado "
            "(CLI: --segredo-confirmado); caso contrário, remova o valor."
        )


def eh_arquivo_env(caminho):
    nome = PurePosixPath(caminho).name
    if nome == ".env" or nome.startswith(".env."):
        return not nome.endswith(".example")
    return nome.endswith(".env")
