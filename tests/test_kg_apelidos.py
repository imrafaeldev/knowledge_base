"""Apelidos automáticos, sugestões e sinônimos do projeto (spec grafo-conhecimento/modelo, "Apelidos")."""

import json
import unittest

from kg_apoio import WorkspaceTeste
from kglib import apelidos


class ApelidosUnidadeTest(unittest.TestCase):
    """O módulo puro (spec: sigla, léxico PT↔EN, expansão)."""

    def test_sigla_do_titulo(self):
        self.assertEqual(apelidos.sigla_do_titulo("Know Your Customer (KYC) antes do saque"), ["KYC", "Know Your Customer"])
        self.assertEqual(apelidos.sigla_do_titulo("Saque (saque) rápido"), [])  # parêntese não é sigla da expressão
        self.assertEqual(apelidos.sigla_do_titulo("Simples (SEM) caso"), [])

    def test_expansao_de_sigla(self):
        self.assertEqual(apelidos.expansao_de_sigla("Validação com KYC e AML"), ["Know Your Customer", "Anti-Money Laundering"])
        self.assertEqual(apelidos.expansao_de_sigla("Know Your Customer"), [])  # já expandido

    def test_gerados_titulo_anterior(self):
        self.assertEqual(apelidos.gerados("Carteira e ledger", "Wallet"), [("Wallet", "titulo-anterior")])
        self.assertEqual(apelidos.gerados("Wallest", "Wallet"), [])  # correção de digitação (distância <= 2)
        self.assertEqual(apelidos.gerados("Carteira e ledger", "Wallet", rejeitados=["wallet"]), [])

    def test_sugeridos_traducao_e_sinonimos(self):
        sug = apelidos.sugeridos("Withdrawal limits")
        self.assertIn({"apelido": "limites de saque", "motivo": "traducao de withdrawal limits"}, sug)
        sug = apelidos.sugeridos("Saque exige KYC", sinonimos=[["saque", "withdrawal"]])
        self.assertIn({"apelido": "withdrawal", "motivo": "sinonimo de projeto de saque"}, sug)
        # termo que o nó já tem (no título) não é sugerido
        self.assertFalse(any(apelidos._norm(s["apelido"]) == "kyc" for s in sug))


class ApelidosAutomaticosTest(WorkspaceTeste):
    """Geração em adicionar-no/atualizar-no (spec, "Apelidos gerados automaticamente")."""

    def criar_wallet(self):
        self.kg("adicionar-no", "--tipo", "servico", "--id", "servico:enginex-wallet", "--titulo", "Wallet",
                "--resumo", "Ledger financeiro.", "--fonte", "codigo:enginex-wallet:CLAUDE.md")

    def test_titulo_renomeado_vira_apelido_com_origem(self):
        self.criar_wallet()
        self.kg("atualizar-no", "servico:enginex-wallet", "--titulo", "Carteira e ledger")
        no = self.no("servico:enginex-wallet")
        self.assertIn("Wallet", no["apelidos"])
        self.assertEqual(no["apelidosOrigem"], {"Wallet": "titulo-anterior"})

    def test_correcao_de_digitacao_nao_vira_apelido(self):
        self.criar_wallet()
        self.kg("atualizar-no", "servico:enginex-wallet", "--titulo", "Wallest")
        self.assertNotIn("apelidos", self.no("servico:enginex-wallet"))

    def test_sigla_no_titulo_na_criacao(self):
        self.kg("adicionar-no", "--tipo", "regra-negocio", "--id", "regra-negocio:kyc-antes-do-saque",
                "--titulo", "Know Your Customer (KYC) antes do saque", "--resumo", "O saque exige KYC aprovado.",
                "--fonte", "conversa:kyc")
        no = self.no("regra-negocio:kyc-antes-do-saque")
        self.assertEqual(no["apelidos"], ["KYC", "Know Your Customer"])
        self.assertEqual(set(no["apelidosOrigem"].values()), {"sigla-do-titulo"})

    def test_apelido_removido_nao_volta(self):
        self.criar_wallet()
        self.kg("atualizar-no", "servico:enginex-wallet", "--titulo", "Carteira e ledger")  # ganha "Wallet"
        self.kg("atualizar-no", "servico:enginex-wallet", "--remover-apelido", "Wallet")
        no = self.no("servico:enginex-wallet")
        self.assertNotIn("apelidos", no)
        self.assertIn("wallet", no["apelidosRejeitados"])
        self.kg("atualizar-no", "servico:enginex-wallet", "--titulo", "Carteira e ledger do jogador")
        no = self.no("servico:enginex-wallet")
        self.assertNotIn("Wallet", no.get("apelidos", []))  # "Wallet" não voltou a ser gerado
        self.assertIn("Carteira e ledger", no.get("apelidos", []))  # o título anterior (distante) sim


class ApelidosSugeridosTest(WorkspaceTeste):
    """Sugestões na criação, atualização e leitura (spec, "Apelidos sugeridos"): nunca gravadas."""

    def test_sugestao_de_traducao_na_criacao(self):
        r = self.kg_json("adicionar-no", "--tipo", "conceito", "--titulo", "Withdrawal limits",
                         "--resumo", "Limites do saque diário.", "--fonte", "conversa:wl")
        self.assertIn({"apelido": "limites de saque", "motivo": "traducao de withdrawal limits"},
                      r["apelidosSugeridos"])
        self.assertNotIn("apelidos", self.no("conceito:withdrawal-limits"))  # nada foi gravado

    def test_sugestao_na_atualizacao_e_no_mostrar(self):
        self.kg("adicionar-no", "--tipo", "conceito", "--id", "conceito:saque-kyc", "--titulo", "Saque exige KYC",
                "--resumo", "Regra do saque.", "--fonte", "conversa:sk")
        self.kg("sinonimos", "adicionar", "saque", "withdrawal")
        r = self.kg_json("atualizar-no", "conceito:saque-kyc", "--resumo", "Regra do saque e do KYC.")
        self.assertIn({"apelido": "withdrawal", "motivo": "sinonimo de projeto de saque"}, r["apelidosSugeridos"])
        self.assertNotIn("apelidosSugeridos", self.no("conceito:saque-kyc"))  # só na resposta
        m = self.kg_json("mostrar", "conceito:saque-kyc")
        self.assertIn({"apelido": "withdrawal", "motivo": "sinonimo de projeto de saque"}, m["apelidosSugeridos"])
        # busca pelo sinônimo expandido acha o nó
        self.assertIn("conceito:saque-kyc", [x["id"] for x in self.kg_json("buscar", "withdrawal")["resultados"]])


class SinonimosTest(WorkspaceTeste):
    """Edição atômica de 'sinonimos' no schema.json (spec, "Sinônimos do projeto mantidos por agentes")."""

    def _schema(self):
        return json.loads((self.dados / "schema.json").read_text(encoding="utf-8"))

    def test_listar_adicionar_e_remover(self):
        self.assertEqual(self.kg_json("sinonimos", "listar"), {"sinonimos": []})
        r = self.kg_json("sinonimos", "adicionar", "carteira", "wallet")
        self.assertEqual(r["sinonimos"], [["carteira", "wallet"]])
        self.assertEqual(self._schema()["sinonimos"], [["carteira", "wallet"]])  # gravado no schema
        self.kg_json("sinonimos", "adicionar", "saque", "withdrawal")
        r = self.kg_json("sinonimos", "listar")
        self.assertEqual(r["sinonimos"], [["carteira", "wallet"], ["saque", "withdrawal"]])
        r = self.kg_json("sinonimos", "remover", "wallet")
        self.assertEqual(r["removido"], ["carteira", "wallet"])
        self.assertEqual(self._schema()["sinonimos"], [["saque", "withdrawal"]])

    def test_termo_em_dois_grupos_falha_e_nao_altera(self):
        self.kg_json("sinonimos", "adicionar", "carteira", "wallet")
        antes = (self.dados / "schema.json").read_bytes()
        erro = self.kg("sinonimos", "adicionar", "wallet", "conta", esperar=1)
        self.assertIn("termo 'wallet' já está no grupo [carteira, wallet]", erro.stderr)
        self.assertEqual((self.dados / "schema.json").read_bytes(), antes)

    def test_validacoes_sem_alterar_o_arquivo(self):
        antes = (self.dados / "schema.json").read_bytes()
        for termos in (("saque",), ("saque", "saque"), ("limite de saque", "wallet")):
            r = self.kg("sinonimos", "adicionar", *termos, esperar=1)
            self.assertEqual((self.dados / "schema.json").read_bytes(), antes, termos)

    def test_remover_termo_inexistente(self):
        erro = self.kg("sinonimos", "remover", "wallet", esperar=1)
        self.assertIn("nenhum grupo contém wallet", erro.stderr)

    def test_manutencao_propoe_grupos_minerados_sem_aplicar(self):
        for i in range(3):
            self.kg("adicionar-no", "--tipo", "conceito", "--id", f"conceito:med-{i}",
                    "--titulo", f"Medição {i} da carteira", "--resumo", f"Medição {i} da carteira do jogador.",
                    "--apelido", "wallet", "--fonte", "conversa:m")
        r = self.kg_json("manutencao", "--sinonimos")
        grupos = {tuple(g["grupo"]) for g in r["sinonimosSugeridos"]}
        self.assertIn(("carteira", "wallet"), grupos)
        sugerido = next(g for g in r["sinonimosSugeridos"] if tuple(g["grupo"]) == ("carteira", "wallet"))
        self.assertEqual(len(sugerido["nos"]), 3)
        self.assertEqual(self._schema().get("sinonimos"), [])  # nada foi aplicado
        # e o grupo sugerido passa a valer quando o agente o adiciona
        self.kg_json("sinonimos", "adicionar", "carteira", "wallet")
        self.assertEqual(self._schema()["sinonimos"], [["carteira", "wallet"]])
