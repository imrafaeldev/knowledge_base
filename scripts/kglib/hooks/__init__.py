"""Integração de sessão por host (spec protocolo-agentes, hooks e plugin): o núcleo decide, o adaptador formata."""

import os
import sys
import traceback

from . import nucleo
from . import claude, codex, opencode

ADAPTADORES = {"claude": claude, "codex": codex, "opencode": opencode}


def processar(host, evento, entrada, raiz):
    """Saída (texto) para o host, ou None quando não há o que dizer. Nunca lança: hook não derruba a sessão.

    `KG_HOOKS=0` devolve a saída neutra; falha de leitura ou de dados também (spec: o briefing e a cobrança
    são omitidos, nunca bloqueiam). `KG_DEBUG=1` ecoa a exceção no stderr."""
    modulo = ADAPTADORES.get(host)
    if modulo is None:
        return None
    try:
        comum = modulo.normalizar(evento, entrada or {})
        if comum is None or not nucleo.hooks_ativos():
            return modulo.neutro(evento) or None
        from ..armazenamento import dir_conhecimento
        dir_dados = dir_conhecimento(raiz)
        if comum["evento"] == "inicio":
            return modulo.formatar("inicio", nucleo.inicio(host, comum["sessao"], raiz, dir_dados, comum.get("cwd"),
                                                           origem=comum.get("origem")))
        if comum["evento"] == "editou":
            nucleo.editou(host, comum["sessao"])
            return modulo.neutro("editou") or None
        if comum["evento"] == "parada":
            motivo = nucleo.parada(host, comum["sessao"], dir_dados, continuado=comum.get("continuado", False))
            return modulo.formatar("parada", motivo) or None
        if comum["evento"] == "compactar":
            return modulo.formatar("compactar", nucleo.compactar()) or None
        return modulo.neutro(evento) or None
    except Exception:  # noqa: BLE001 — qualquer falha do kg não pode travar a sessão do agente
        if os.environ.get("KG_DEBUG"):
            traceback.print_exc(file=sys.stderr)
        try:
            return modulo.neutro(evento) or None
        except Exception:  # noqa: BLE001
            return None
