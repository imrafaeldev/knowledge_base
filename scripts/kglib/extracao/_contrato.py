"""Contrato dos extratores: o que cada um devolve à orquestração (que é a única a tocar no grafo)."""

from dataclasses import dataclass, field
import re

from .. import ErroKG


class ErroExtracao(ErroKG):
    """Erro acionável da extração: código estável, caminho na configuração e dica de correção."""

    def __init__(self, codigo, mensagem, caminho="", dica=""):
        self.codigo, self.mensagem, self.caminho, self.dica = codigo, mensagem, caminho, dica
        super().__init__(mensagem + (f" [{caminho}]" if caminho else "") + (f" — {dica}" if dica else ""))

    def como_dict(self):
        return {"codigo": self.codigo, "mensagem": self.mensagem, "caminho": self.caminho, "dica": self.dica}


@dataclass
class Item:
    """Um elemento estrutural encontrado no código.

    `chave` é o id estável do nó; `resumo` é a parte do resumo que não depende de quem usa o item (a orquestração
    acrescenta os serviços ligados); `relacao` é o tipo da aresta serviço → item (None: só fonte, sem aresta);
    `caminho`/`linhas` apontam a declaração no repositório extraído.
    """

    tipo: str
    chave: str
    titulo: str
    resumo: str
    caminho: str
    linhas: list
    relacao: str = None
    descricao: str = ""
    extrator: str = ""
    extra: dict = field(default_factory=dict)


@dataclass
class NaoInterpretado:
    """Algo que um extrator reconheceu como candidato mas não conseguiu interpretar (não vira nó)."""

    extrator: str
    arquivo: str
    linha: int
    trecho: str
    motivo: str

    def como_dict(self):
        return {"extrator": self.extrator, "arquivo": self.arquivo, "linha": self.linha, "trecho": self.trecho,
                "motivo": self.motivo}


def id_seguro(texto):
    """Parte de id kebab-case (a-z, 0-9) a partir de rota, tabela ou tópico; vazio se nada sobra."""
    from ..modelo import slugificar

    return re.sub(r"-+", "-", slugificar(texto)).strip("-")
