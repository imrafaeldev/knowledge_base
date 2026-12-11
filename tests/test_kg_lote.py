"""Lote atômico de escritas (spec grafo-conhecimento/modelo, "Lote atômico de escritas")."""

import json

from kg_apoio import WorkspaceTeste


def lote_json(self, lote, *args, **kw):
    (self.dados / "lote.json").write_text(json.dumps(lote, ensure_ascii=False), encoding="utf-8")
    return self.kg("registrar", "--de-json", str(self.dados / "lote.json"), *args, **kw)


class LoteTest(WorkspaceTeste):
    def setUp(self):
        super().setUp()
        self.criar_base()

    def lote(self, operacoes, **extras):
        return {"operacoes": operacoes, **extras}

    def erro_do_lote(self, lote, *args):
        r = lote_json(self, lote, *args, "--json", esperar=1)
        return json.loads(r.stderr)

    def test_erro_na_terceira_operacao_nada_e_gravado(self):
        antes = self.bytes_grafo()
        lote = self.lote([
            {"op": "criar_no", "tipo": "conceito", "titulo": "Pool de domínios", "resumo": "Domínios por tenant.",
             "fontes": ["conversa:a"]},
            {"op": "ligar", "origem": "conceito:pool-de-dominios", "tipo": "depende-de",
             "destino": "servico:enginex-wallet", "descricao": "O pool serve o wallet."},
            {"op": "criar_no", "tipo": "conceito", "titulo": "Conta", "resumo": "Conta do usuário.",
             "fontes": ["codigo:enginex-wallet:nao-existe.go"]},
        ])
        e = self.erro_do_lote(lote)
        self.assertEqual(e["codigo"], "LOTE_COM_ERROS")
        self.assertEqual(len(e["erros"]), 1)
        self.assertTrue(e["erros"][0]["caminho"].startswith("operacoes[2].fontes[0]"), e["erros"][0])
        self.assertEqual(self.bytes_grafo(), antes)  # nada foi gravado

    def test_varios_erros_de_uma_vez(self):
        antes = self.bytes_grafo()
        lote = self.lote([
            {"op": "criar_no", "tipo": "coisa", "titulo": "A", "resumo": "Resumo de A.", "fontes": ["conversa:a"],
             "ilhado_permitido": "teste"},
            {"op": "criar_no", "tipo": "outra-coisa", "titulo": "B", "resumo": "Resumo de B.", "fontes": ["conversa:b"],
             "ilhado_permitido": "teste"},
        ])
        e = self.erro_do_lote(lote)
        self.assertEqual([x["caminho"] for x in e["erros"]], ["operacoes[0]", "operacoes[1]"])
        self.assertEqual(self.bytes_grafo(), antes)

    def test_no_novo_ligado_no_mesmo_lote(self):
        lote = self.lote([
            {"op": "criar_no", "ref": "$limite", "tipo": "regra-negocio", "titulo": "Limite diário de saque",
             "resumo": "O saque diário tem limite por usuário.", "fontes": ["conversa:limite"]},
            {"op": "ligar", "origem": "servico:enginex-wallet", "tipo": "aplica-regra", "destino": "$limite",
             "descricao": "O serviço limita o saque diário."},
        ])
        r = lote_json(self, lote, "--json")
        resposta = json.loads(r.stdout)
        self.assertEqual(resposta["criados"], ["regra-negocio:limite-diario-de-saque"])
        self.assertEqual(resposta["refs"], {"$limite": "regra-negocio:limite-diario-de-saque"})
        self.assertIn("servico:enginex-wallet|aplica-regra|regra-negocio:limite-diario-de-saque",
                      [a["id"] for a in self.grafo()["arestas"]])

    def test_esqueceu_de_ligar_falha_com_no_ilhado(self):
        antes = self.bytes_grafo()
        lote = self.lote([
            {"op": "criar_no", "ref": "$a", "tipo": "conceito", "titulo": "Tolerância de retry no envio",
             "resumo": "Numero maximo de tentativas de envio antes de desistir.", "fontes": ["conversa:a"]},
            {"op": "criar_no", "ref": "$b", "tipo": "conceito", "titulo": "Cobrança por carteira",
             "resumo": "Como a cobrança divide o valor entre carteiras.", "fontes": ["conversa:b"]},
            {"op": "criar_no", "ref": "$c", "tipo": "conceito", "titulo": "Auditoria do lote",
             "resumo": "Registro de auditoria dos lotes processados.", "fontes": ["conversa:c"]},
            {"op": "ligar", "origem": "$a", "tipo": "relacionado-a", "destino": "$b", "descricao": "A e B juntos."},
        ])
        e = self.erro_do_lote(lote)
        ilhados = [x for x in e["erros"] if x["codigo"] == "NO_ILHADO"]
        self.assertEqual(ilhados, [{"caminho": "operacoes[2]", "codigo": "NO_ILHADO",
                                    "mensagem": "o nó conceito:auditoria-do-lote terminaria o lote sem aresta alguma",
                                    "dica": "ligue-o no próprio lote (origem/destino) ou declare ilhado_permitido com o motivo"}])
        self.assertEqual(self.bytes_grafo(), antes)

    def test_ilhado_permitido_com_motivo(self):
        lote = self.lote([
            {"op": "criar_no", "tipo": "conceito", "titulo": "Nó âncora", "resumo": "Âncora legítima do grafo.",
             "fontes": ["conversa:ancora"], "ilhado_permitido": "nó-âncora de referência"},
        ])
        r = lote_json(self, lote, "--json")
        resposta = json.loads(r.stdout)
        self.assertEqual(resposta["criados"], ["conceito:no-ancora"])
        no = self.no("conceito:no-ancora")
        self.assertTrue(any("ilhado permitido: nó-âncora de referência" in (h.get("nota") or "")
                            for h in no["ciclo"]["historico"]))

    def test_simular_nao_grava(self):
        antes = self.bytes_grafo()
        lote = self.lote([
            {"op": "criar_no", "tipo": "conceito", "titulo": "Só na simulação", "resumo": "Não deve ser gravado.",
             "fontes": ["conversa:sim"], "ilhado_permitido": "simulação"},
        ], simular=True)
        r = lote_json(self, lote, "--json")
        resposta = json.loads(r.stdout)
        self.assertEqual(resposta["criados"], ["conceito:so-na-simulacao"])
        self.assertEqual(self.bytes_grafo(), antes)  # nada foi gravado
        # a simulação da CLI também não exige autor
        self.env.pop("KG_AGENTE")
        r = lote_json(self, lote, "--json", "--simular")
        self.assertEqual(r.returncode, 0)

    def test_por_e_tarefa_do_lote_valem_para_todas(self):
        lote = self.lote([
            {"op": "criar_no", "tipo": "conceito", "titulo": "Medição do pool", "resumo": "Medição do lote.",
             "fontes": ["conversa:med"]},
            {"op": "ligar", "origem": "conceito:medicao-do-pool", "tipo": "depende-de",
             "destino": "servico:enginex-wallet", "descricao": "A medição observa o wallet."},
        ], tarefa="IE-900", por="agente-lote")
        lote_json(self, lote, "--por", "agente-lote")
        no = self.no("conceito:medicao-do-pool")
        self.assertIn("tarefa-ie-900", no["tags"])
        self.assertEqual(no["origem"]["criadoPor"], "agente-lote")

    def test_referencia_invalida(self):
        lote = self.lote([
            {"op": "ligar", "origem": "$nunca", "tipo": "relacionado-a", "destino": "servico:enginex-wallet",
             "descricao": "ref antes de declarar."},
        ])
        e = self.erro_do_lote(lote)
        self.assertEqual(e["erros"][0]["codigo"], "LOTE_REFERENCIA_INVALIDA")

        lote = self.lote([
            {"op": "criar_no", "ref": "$x", "tipo": "conceito", "titulo": "Um conceito X",
             "resumo": "Primeira declaração de X.", "fontes": ["conversa:x"]},
            {"op": "criar_no", "ref": "$x", "tipo": "conceito", "titulo": "Outro conceito X",
             "resumo": "Segunda declaração de X.", "fontes": ["conversa:y"]},
            {"op": "ligar", "origem": "$x", "tipo": "relacionado-a", "destino": "servico:enginex-wallet",
             "descricao": "liga o X."},
        ])
        e = self.erro_do_lote(lote)
        self.assertTrue(any(x["codigo"] == "LOTE_REFERENCIA_INVALIDA" and "duas vezes" in x["mensagem"]
                            for x in e["erros"]))

    def test_erro_de_criacao_marca_consequencia(self):
        lote = self.lote([
            {"op": "criar_no", "ref": "$x", "tipo": "coisa", "titulo": "Tipo inválido",
             "resumo": "Vai falhar.", "fontes": ["conversa:x"]},
            {"op": "ligar", "origem": "$x", "tipo": "relacionado-a", "destino": "servico:enginex-wallet",
             "descricao": "usa a ref que falhou."},
        ])
        e = self.erro_do_lote(lote)
        consequencias = [x for x in e["erros"] if x.get("consequencia")]
        self.assertEqual(len(consequencias), 1)
        self.assertEqual(consequencias[0]["caminho"], "operacoes[1].origem")

    def test_limite_de_operacoes(self):
        lote = self.lote([{"op": "criar_no", "tipo": "conceito", "titulo": f"Nó {i}", "resumo": f"Resumo {i}.",
                           "fontes": ["conversa:a"], "ilhado_permitido": "lote grande"} for i in range(101)])
        e = self.erro_do_lote(lote)
        self.assertEqual(e["codigo"], "DSL_ESQUEMA_INVALIDO")

    def test_atualizar_e_revalidar_no_lote(self):
        lote = self.lote([
            {"op": "atualizar_no", "id": "servico:enginex-wallet", "resumo": "Ledger financeiro da plataforma.",
             "por": "claude"},
            {"op": "revalidar", "id": "regra-negocio:saque-exige-kyc-aprovado", "resultado": "inalterado"},
        ])
        r = lote_json(self, lote, "--json")
        resposta = json.loads(r.stdout)
        self.assertEqual(resposta["alterados"], ["servico:enginex-wallet"])
        self.assertEqual(resposta["revalidados"],
                         [{"id": "regra-negocio:saque-exige-kyc-aprovado", "resultado": "inalterado"}])
        self.assertEqual(self.no("servico:enginex-wallet")["resumo"], "Ledger financeiro da plataforma.")

    def test_segredo_confirmado_por_operacao(self):
        lote = self.lote([
            {"op": "criar_no", "tipo": "conceito", "titulo": "Segredo no lote",
             "resumo": "token=abc123secretvalue", "fontes": ["conversa:s"], "ilhado_permitido": "teste"},
        ])
        e = self.erro_do_lote(lote)
        self.assertIn("segredo", e["erros"][0]["mensagem"].lower())
        # a confirmação do lote inteiro não vale: só a operação que declara
        lote = self.lote(lote["operacoes"], segredo_confirmado=True)
        e = self.erro_do_lote(lote)
        self.assertIn("segredo", e["erros"][0]["mensagem"].lower())
        lote["operacoes"][0]["segredo_confirmado"] = True
        lote_json(self, lote, "--json")
        self.assertIn("conceito:segredo-no-lote", [n["id"] for n in self.grafo()["nos"]])
