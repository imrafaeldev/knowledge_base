"""Configuração dos harnesses (Codex, Claude Code e OpenCode): perfis por papel, capacidades, adapters e painel local.

A configuração é local da máquina (`$KG_CONFIG_DIR`, senão `$XDG_CONFIG_HOME/kg`, senão `~/.config/kg`), separada dos
dados versionados dos projetos, e nunca guarda credenciais: autenticação é a de cada harness.
"""

from ..canvas_dsl import ErroDSL

HARNESSES = ("codex", "claude", "opencode")
PAPEIS = ("simples", "medio", "alto", "complexo", "orquestrador")


class ErroHarness(ErroDSL):
    def __init__(self, codigo, mensagem, caminho="", dica="", erros=None, extra=None):
        super().__init__(codigo, mensagem, caminho, dica, erros)
        self.extra = extra or {}

    def como_dict(self):
        return dict(super().como_dict(), **self.extra)


def conferir_harness(h):
    if h not in HARNESSES:
        raise ErroHarness("HARNESS_DESCONHECIDO", f"harness desconhecido: {h!r}", "harness",
                          "Use " + ", ".join(HARNESSES))
    return h
