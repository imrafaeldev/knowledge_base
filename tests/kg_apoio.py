"""Apoio comum aos testes do grafo de conhecimento."""

import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

RAIZ_REAL = Path(__file__).resolve().parents[1]
SCRIPT = RAIZ_REAL / "scripts" / "kg.py"
sys.path.insert(0, str(RAIZ_REAL / "scripts"))

AGORA = "2026-01-01T00:00:00Z"
PROJETO = "teste"

CODIGO_SAQUE = """package withdraw

// Saque só é permitido com KYC aprovado.
func (s *Service) Validar(u User) error {
	if u.KYC != Aprovado {
		return ErrKYCPendente
	}
	return nil
}
"""


class WorkspaceTeste(unittest.TestCase):
    """Cria um workspace temporário com schema, um repo git falso e documentação."""

    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="kg-teste-"))
        self.dados = self.tmp / "data" / PROJETO
        self.dados.mkdir(parents=True)
        shutil.copy(RAIZ_REAL / "knowledge" / "schema.json", self.dados / "schema.json")
        repo = self.tmp / "enginex-projects" / "enginex-wallet"
        (repo / "internal" / "withdraw").mkdir(parents=True)
        (repo / "internal" / "withdraw" / "service.go").write_text(CODIGO_SAQUE, encoding="utf-8")
        (repo / "CLAUDE.md").write_text("# Wallet\n\nLedger financeiro da plataforma.\n", encoding="utf-8")
        (repo / ".env").write_text("DB_PASSWORD=x\n", encoding="utf-8")
        git = ["git", "-C", str(repo), "-c", "user.email=t@t", "-c", "user.name=t"]
        subprocess.run(git[:3] + ["init", "-q"], check=True)
        subprocess.run(git + ["add", "."], check=True)
        subprocess.run(git + ["commit", "-qm", "init"], check=True)
        docs = self.tmp / "docs" / "documentacao-tecnica-da-plataforma-enginex"
        (docs / "servicos-referencia").mkdir(parents=True)
        (docs / "index.md").write_text("# Documentação\n\nÍndice técnico.\n", encoding="utf-8")
        (docs / "servicos-referencia" / "index.md").write_text(
            "<!-- origem -->\n\n# Serviços — Referência\n\nResponsabilidades dos serviços.\n", encoding="utf-8")
        self.env = dict(os.environ, KG_RAIZ=str(self.tmp), KG_REPO=str(self.tmp),
                          KG_PROJETO=PROJETO, KG_AGORA=AGORA)
        # escrita exige autor (AUTORIA_AUSENTE sem ele); sessão fixa deixa o histórico determinístico
        self.env.update(KG_AGENTE="teste", KG_SESSAO="s-teste")

    def tearDown(self):
        shutil.rmtree(self.tmp)

    def kg(self, *args, agora=None, entrada=None, esperar=0):
        env = dict(self.env)
        if agora:
            env["KG_AGORA"] = agora
        r = subprocess.run([sys.executable, str(SCRIPT), *args], capture_output=True, text=True,
                           env=env, input=entrada)
        if esperar is not None:
            self.assertEqual(r.returncode, esperar, f"kg {' '.join(args)}\nstdout:{r.stdout}\nstderr:{r.stderr}")
        return r

    def kg_json(self, *args, **kw):
        return json.loads(self.kg(*args, "--json", **kw).stdout)

    def grafo(self):
        return json.loads((self.dados / "graph.json").read_text(encoding="utf-8"))

    def bytes_grafo(self):
        return (self.dados / "graph.json").read_bytes()

    def no(self, nid):
        return next(n for n in self.grafo()["nos"] if n["id"] == nid)

    def criar_base(self):
        """Serviço wallet + regra de saque ligados por aresta."""
        self.kg("adicionar-no", "--tipo", "servico", "--id", "servico:enginex-wallet", "--titulo", "enginex-wallet",
                "--resumo", "Ledger financeiro.", "--fonte", "codigo:enginex-wallet:CLAUDE.md")
        self.kg("adicionar-no", "--tipo", "regra-negocio", "--titulo", "Saque exige KYC aprovado",
                "--resumo", "Um saque só é aceito quando o KYC do usuário está aprovado.", "--tag", "saque,kyc",
                "--fonte", "codigo:enginex-wallet:internal/withdraw/service.go:4-8")
        self.kg("ligar", "servico:enginex-wallet", "aplica-regra", "regra-negocio:saque-exige-kyc-aprovado",
                "--descricao", "O serviço de saque valida o KYC antes de debitar o ledger.", "--proximidade", "0.9")


def sem_editoriais(avisos):
    """Avisos estruturais/de qualidade, sem a inspeção editorial (que fixtures sintéticas não precisam satisfazer)."""
    return [a for a in avisos if a.get("nivel") != "editorial"]
