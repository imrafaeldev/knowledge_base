"""Apoio dos testes das specs/Changes: contratos de exemplo, um workspace com projeto e atalhos do ciclo de vida."""

import json
import os
from pathlib import Path
import stat
from unittest.mock import patch

from kg_apoio import RAIZ_REAL, WorkspaceTeste

from kglib.normas import mudancas, servico

CAP = "saque/limite"
FONTE = "codigo:enginex-wallet:internal/withdraw/service.go:4-8"
SERVICO = "servico:enginex-wallet"
REGRA = "regra-negocio:saque-exige-kyc-aprovado"
# montado em duas partes: tem o formato de um token (para o detector de segredos) sem ser um literal no repositório
TOKEN_FALSO = "ghp_" + "abcdefghijklmnopqrstuvwxyz0123456789"
CLASSE = {"criterios": {"risco": 1, "alcance": 0}, "justificativa": "alteração localizada e testável"}


def cenario(cid="acima-do-limite", nome="Acima do limite"):
    return {"id": cid, "nome": nome, "passos": ["WHEN o saque passa do limite diário", "THEN o saque é recusado"]}


def conteudo(texto="O sistema DEVE recusar saques acima do limite diário.", cenarios=None, **extra):
    return {"enunciado": texto, "cenarios": cenarios or [cenario()], **extra}


def contrato(cid="limite-saque", deltas=None, tarefas=None, **extra):
    deltas = deltas if deltas is not None else [
        {"id": "d1", "capacidade": CAP, "operacao": "adicionar", "requisito": "limite-diario", "nome": "Limite diário",
         "conteudo": conteudo()}]
    tarefas = tarefas if tarefas is not None else [
        {"id": "1.1", "titulo": "Validar o limite no serviço", "escopo": ["enginex-projects/enginex-wallet/internal"]}]
    return {"id": cid, "titulo": "Limite de saque", "objetivo": "Recusar saques acima do limite diário.",
            "escopo": ["serviço de saque"], "naoObjetivos": ["limite mensal"], "design": "Validar antes do débito.",
            "decisoes": [{"id": "dec1", "titulo": "Validar no serviço", "texto": "A regra fica no domínio."}],
            "deltas": deltas, "tarefas": tarefas, **extra}


def delta_modificar(requisito="limite-diario", did="d1", texto="O sistema DEVE recusar e registrar o saque.",
                    cenarios=None, cap=CAP):
    return {"id": did, "capacidade": cap, "operacao": "modificar", "requisito": requisito,
            "conteudo": conteudo(texto, cenarios)}


class NormasTeste(WorkspaceTeste):
    def setUp(self):
        super().setUp()
        self.config_dir = self.tmp / "config-kg"
        self.env.update(KG_CONFIG_DIR=str(self.config_dir), HOME=str(self.tmp / "home"),
                        KG_UI_DIR=str(self.tmp / "ui"))
        self.env.pop("CODEX_HOME", None)
        self.env.pop("XDG_CONFIG_HOME", None)
        self._ambiente = patch.dict(os.environ, self.env, clear=True)
        self._ambiente.start()
        self.raiz = self.tmp
        self.criar_base()

    def tearDown(self):
        self._ambiente.stop()
        super().tearDown()

    # ------------------------------------------------------------ atalhos

    def p(self, **kw):
        return {"por": "teste", "sessao": "s-teste", **kw}

    def criar(self, c=None, classes=None):
        c = c or contrato()
        classes = classes if classes is not None else {t["id"]: CLASSE for t in c["tarefas"]}
        return servico.criar(self.raiz, self.p(contrato=c, classificacoes=classes))

    def estado(self, cid="limite-saque"):
        return json.loads((self.dados / "changes" / cid / "estado.json").read_text(encoding="utf-8"))

    def revisao(self, cid="limite-saque"):
        return self.estado(cid)["revisao"]

    def aprovar(self, cid="limite-saque"):
        rev = self.revisao(cid)
        mudancas.propor(self.raiz, cid, rev, por="teste")
        mudancas.aprovar(self.raiz, cid, rev, "Rafael", "sim, aprovo a revisão", por="teste")

    def iniciar(self, cid="limite-saque"):
        self.aprovar(cid)
        mudancas.iniciar(self.raiz, cid, self.revisao(cid), por="teste")

    def evidencia(self, ref=f"{CAP}#limite-diario#acima-do-limite", resultado="aprovado", cid="limite-saque", **extra):
        dados = {"cenario": ref, "tipo": "teste", "resultado": resultado, "ambiente": "local",
                 "comando": "go test ./...", "fontes": [FONTE], **extra}
        return mudancas.registrar_evidencia(self.raiz, cid, self.revisao(cid), dados, por="teste")

    def concluir(self, cid="limite-saque"):
        """Conclui todas as tarefas (em ordem de dependência) e comprova todos os cenários."""
        c = servico.obter(self.raiz, {"id": cid})["contrato"]
        feitas = set()
        while len(feitas) < len(c["tarefas"]):
            for t in c["tarefas"]:
                if t["id"] not in feitas and set(t["depende"]) <= feitas:
                    mudancas.atualizar_tarefa(self.raiz, cid, t["id"], "concluida", self.revisao(cid), por="teste")
                    feitas.add(t["id"])
        for d in c["deltas"]:
            for cen in (d.get("conteudo") or {}).get("cenarios", []):
                self.evidencia(f"{d['capacidade']}#{d['requisito']}#{cen['id']}", cid=cid)

    def arquivar(self, cid="limite-saque"):
        mudancas.verificar(self.raiz, cid, self.revisao(cid), por="teste")
        return mudancas.arquivar(self.raiz, cid, self.revisao(cid), por="teste")

    def completar(self, c=None, cid=None):
        """Cria, aprova, implementa e arquiva uma Change."""
        c = c or contrato()
        self.criar(c)
        self.iniciar(c["id"])
        self.concluir(c["id"])
        return self.arquivar(c["id"])

    def spec(self, cap=CAP):
        return servico.spec_obter(self.raiz, {"capacidade": cap})

    def erro(self, codigo, funcao, *args, **kwargs):
        from kglib import ErroKG
        with self.assertRaises(ErroKG) as ctx:
            funcao(*args, **kwargs)
        self.assertEqual(getattr(ctx.exception, "codigo", None), codigo, str(ctx.exception))
        return ctx.exception

    # ------------------------------------------------------------ harnesses falsos

    def harnesses_falsos(self, modelos_openai=("gpt-teste", "gpt-mini")):
        """Executáveis falsos de claude/codex/opencode e o catálogo do Codex num HOME descartável."""
        binarios = self.tmp / "bin"
        binarios.mkdir(exist_ok=True)
        catalogo = {"location": {}, "data": [
            {"id": "m-grande", "providerID": "prov-a", "variants": [{"id": "low"}, {"id": "high"}], "enabled": True},
            {"id": "m-pequeno", "providerID": "prov-b", "variants": [{"id": "low"}], "enabled": True},
            {"id": "m-fora", "providerID": "prov-c", "variants": [], "enabled": False}]}
        arquivo = self.tmp / "oc-catalogo.json"
        arquivo.write_text(json.dumps(catalogo))
        for nome, versao in (("claude", "9.1.0 (Claude Code)"), ("codex", "codex-cli 9.2.0"), ("opencode", "opencode v9.3.0")):
            script = binarios / nome
            corpo = f'#!/bin/sh\nif [ "$1" = "api" ]; then cat "{arquivo}"; else echo "{versao}"; fi\n'
            script.write_text(corpo)
            script.chmod(script.stat().st_mode | stat.S_IEXEC)
        codex = Path(os.environ["HOME"]) / ".codex"
        codex.mkdir(parents=True, exist_ok=True)
        (codex / "models_cache.json").write_text(json.dumps({"models": [
            {"slug": m, "visibility": "list",
             "supported_reasoning_levels": [{"effort": e} for e in (("low", "high", "xhigh") if i == 0 else ("low",))]}
            for i, m in enumerate(modelos_openai)]}))
        caminho = f"{binarios}:{os.environ['PATH']}"
        os.environ["PATH"] = self.env["PATH"] = caminho
        from kglib.harness import capacidades
        capacidades._CACHE.clear()

    def perfil(self, harness="claude", **troca):
        from kglib.harness import PAPEIS
        base = {"claude": {"provedor": "anthropic", "modelo": "sonnet", "esforco": "medium"},
                "codex": {"provedor": "openai", "modelo": "gpt-teste", "esforco": "high"},
                "opencode": {"provedor": "prov-a", "modelo": "m-grande", "esforco": "high"}}[harness]
        papeis = {p: dict(base) for p in PAPEIS}
        papeis.update(troca)
        return papeis
