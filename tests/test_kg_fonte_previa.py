"""Prévia e estado das fontes (spec visualizador, "Trecho e estado das fontes")."""

import json
import subprocess
from unittest.mock import patch

from kg_apoio import WorkspaceTeste

from kglib import ErroKG
from kglib import fonte_previa

WALLET = "servico:enginex-wallet"
REGRA = "regra-negocio:saque-exige-kyc-aprovado"
SERVICE = "internal/withdraw/service.go"


class FontePreviaTest(WorkspaceTeste):
    def previa(self, item, indice=0, editor=None):
        return fonte_previa.previa(self.tmp, self.dados, item, indice, editor)

    def acrescentar_fonte(self, nid, fonte):
        """Muta o grafo direto: fontes com segredo ou fora do workspace não passariam pela gravação."""
        g = self.grafo()
        next(n for n in g["nos"] if n["id"] == nid)["fontes"].append(fonte)
        (self.dados / "graph.json").write_text(json.dumps(g))

    def test_trecho_com_contexto_estado_e_editor(self):
        self.criar_base()
        d = self.previa(REGRA)  # fonte: service.go linhas 4-8 (arquivo de 9 linhas)
        self.assertEqual(d["estado"], "confere")
        self.assertEqual(d["natureza"], "no")
        self.assertEqual([l["n"] for l in d["trecho"]], list(range(1, 10)))  # ±5 de contexto
        self.assertTrue(d["editor"].startswith("vscode://file/") and d["editor"].endswith(SERVICE + ":4"))
        self.assertNotIn("remoto", d)  # repositório de teste sem remoto
        self.assertNotIn("linhasAtuais", d)

    def test_aresta_e_canvas_como_itens(self):
        self.criar_base()
        aresta = "servico:enginex-wallet|aplica-regra|" + REGRA
        self.kg("ligar", WALLET, "aplica-regra", REGRA, "--descricao", "valida o KYC",
               "--fonte", f"codigo:enginex-wallet:{SERVICE}:4-8")
        d = self.previa(aresta)
        self.assertEqual((d["natureza"], d["estado"]), ("aresta", "confere"))
        doc = {"versao": 1, "titulo": "Fluxo", "fontes": [{"tipo": "codigo", "repo": "enginex-wallet",
                                                           "caminho": SERVICE, "linhas": "4-8"}],
               "secoes": [{"id": "riscos", "titulo": "Riscos",
                           "blocos": [{"id": "b1", "tipo": "markdown", "texto": "Risco alto."}]}]}
        (self.dados / "c.json").write_text(json.dumps(doc))
        self.kg("canvas", "criar", "--de-json", str(self.dados / "c.json"), "--id", "fluxo")
        d = self.previa("fluxo")
        self.assertEqual((d["natureza"], d["estado"]), ("canvas", "confere"))

    def test_indice_e_item_invalidos(self):
        self.criar_base()
        for item, indice in ((REGRA, 9), ("inexistente:x", 0), (REGRA, "x"), (None, 0), (REGRA, None)):
            with self.assertRaises(ErroKG):
                self.previa(item, indice)

    def test_fonte_fora_do_workspace_e_recusada(self):
        self.criar_base()
        fora = self.tmp.parent / "fora-do-workspace.txt"
        fora.write_text("conteúdo fora\n")
        try:
            self.acrescentar_fonte(WALLET, {"tipo": "doc", "caminho": "../../fora-do-workspace.txt", "linhas": [1, 1]})
            with self.assertRaisesRegex(ErroKG, "fora do workspace"):
                self.previa(WALLET, 1)
        finally:
            fora.unlink()

    def test_segredo_no_trecho_aparece_mascarado(self):
        self.criar_base()
        (self.tmp / "alvo.md").write_text('chave = "sk-abcdefghijklmnopqrstuvwx"\nsenha: minhasenha123\n')
        self.acrescentar_fonte(WALLET, {"tipo": "doc", "caminho": "alvo.md", "linhas": [1, 2]})
        d = self.previa(WALLET, 1)
        textos = [l["texto"] for l in d["trecho"]]
        self.assertEqual(textos[0], 'chave = "\u2022\u2022\u2022\u2022"')
        self.assertIn("senha: \u2022\u2022\u2022\u2022", textos[1])
        self.assertNotIn("sk-abcdefghijklmnopqrstuvwx", json.dumps(d))

    def test_movida_mostra_as_linhas_atuais(self):
        self.criar_base()
        repo = self.tmp / "enginex-projects" / "enginex-wallet"
        (repo / SERVICE).write_text("// nova\n// cabeçalho\n// de linhas\n" +
                                    (self.tmp / "enginex-projects" / "enginex-wallet" / SERVICE).read_text())
        d = self.previa(REGRA)
        self.assertEqual((d["estado"], d["linhasAtuais"]), ("movida", [7, 11]))
        self.assertEqual(d["trecho"][0]["n"], 2)  # contexto em torno da nova posição

    def test_indisponivel_e_nao_local(self):
        self.criar_base()
        self.acrescentar_fonte(WALLET, {"tipo": "codigo", "repo": "repo-ausente", "caminho": "x.go", "linhas": [1, 1]})
        d = self.previa(WALLET, 1)
        self.assertEqual(d["estado"], "indisponivel")
        self.assertNotIn("trecho", d)
        self.assertNotIn("editor", d)
        d = self.previa(WALLET, 0)  # CLAUDE.md, repo presente
        self.assertEqual(d["estado"], "confere")
        d = self.previa(REGRA, 0)
        self.assertEqual((d["estado"], d["natureza"]), ("confere", "no"))
        # fonte não local (conversa/pesquisa): só a referência, sem trecho
        self.kg("adicionar-no", "--tipo", "conceito", "--id", "conceito:nao-local",
                "--titulo", "N", "--resumo", "r", "--fonte", "conversa:x", "--fonte", "pesquisa:https://exemplo.com")
        d = self.previa("conceito:nao-local", 0)
        self.assertEqual((d["estado"], "trecho" in d), ("nao-local", False))

    def test_editor_por_variavel_e_recusa_desconhecido(self):
        self.criar_base()
        with patch.dict("os.environ", {"KG_EDITOR": "cursor"}):
            d = self.previa(REGRA)
        self.assertTrue(d["editor"].startswith("cursor://file/"))
        with patch.dict("os.environ", {"KG_EDITOR": "nenhum"}):
            d = self.previa(REGRA)
        self.assertNotIn("editor", d)
        with patch.dict("os.environ", {"KG_EDITOR": "emacs"}):
            with self.assertRaisesRegex(ErroKG, "KG_EDITOR"):
                self.previa(REGRA)
        d = self.previa(REGRA, editor="idea")
        self.assertIn("idea://open?file=", d["editor"])

    def test_remoto_github_e_gitlab_no_commit_gravado(self):
        self.criar_base()
        repo = self.tmp / "enginex-projects" / "enginex-wallet"
        commit = self.no(REGRA)["fontes"][0]["commit"]
        subprocess.run(["git", "-C", str(repo), "remote", "add", "origin",
                        "git@github.com:dono/wallet.git"], check=True, capture_output=True)
        d = self.previa(REGRA)
        self.assertEqual(d["remoto"], f"https://github.com/dono/wallet/blob/{commit}/{SERVICE}#L4-L8")
        subprocess.run(["git", "-C", str(repo), "remote", "set-url", "origin",
                        "https://gitlab.com/dono/wallet.git"], check=True, capture_output=True)
        d = self.previa(REGRA)
        self.assertEqual(d["remoto"], f"https://gitlab.com/dono/wallet/-/blob/{commit}/{SERVICE}#L4-L8")

    def test_trecho_limitado_a_200_linhas(self):
        self.criar_base()
        (self.tmp / "grande.md").write_text("\n".join(f"linha {i}" for i in range(1, 401)))
        self.acrescentar_fonte(WALLET, {"tipo": "doc", "caminho": "grande.md", "linhas": [1, 400]})
        d = self.previa(WALLET, 1)
        self.assertEqual(len(d["trecho"]), fonte_previa.MAX_LINHAS)
        self.assertEqual(d["trecho"][-1]["n"], fonte_previa.MAX_LINHAS)
