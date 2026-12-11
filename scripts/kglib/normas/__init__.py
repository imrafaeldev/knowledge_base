"""Domínio normativo do kg: especificações vigentes, Changes, representações, impacto, conformidade e orquestração.

Fatos observados continuam no grafo (`graph.json`); o que o produto DEVE fazer vive aqui, em TOON, por projeto:
`data/<projeto>/specs/<capacidade>.toon` (vigente) e `data/<projeto>/changes/<id>/` (propostas e histórico).
"""

from ..canvas_dsl import ErroDSL


class ErroNorma(ErroDSL):
    """Erro acionável do domínio normativo (código estável, caminho e dica)."""

    def __init__(self, codigo, mensagem, caminho="", dica="", erros=None, extra=None):
        super().__init__(codigo, mensagem, caminho, dica, erros)
        self.extra = extra or {}

    def como_dict(self):
        return dict(super().como_dict(), **self.extra)
