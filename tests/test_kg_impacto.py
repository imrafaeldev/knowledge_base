"""Impacto, conflitos, conformidade e drift (spec kg-impact-conformance)."""

import json
import unittest

from normas_apoio import CAP, FONTE, REGRA, SERVICO, TOKEN_FALSO, NormasTeste, cenario, contrato, conteudo, delta_modificar

from kglib.normas import mudancas, servico

CODIGO = "enginex-projects/enginex-wallet/internal/withdraw/service.go"
REF = f"{CAP}#limite-diario#acima-do-limite"


class ImpactoTest(NormasTeste):
    def montar_grafo(self):
        """Endpoint exposto pela wallet e consumido pelo serviço de pagamento, que publica um evento."""
        def no(nid, tipo):
            self.kg("adicionar-no", "--tipo", tipo, "--id", nid, "--titulo", nid.split(":")[1], "--resumo",
                    f"{nid} do cenário de impacto.", "--fonte", "codigo:enginex-wallet:CLAUDE.md")

        no("endpoint:saque", "endpoint")
        no("servico:enginex-payment", "servico")
        no("evento:saque-pago", "evento")
        no("servico:enginex-notify", "servico")
        no("conceito:antifraude", "conceito")
        for origem, tipo, destino in ((SERVICO, "expoe", "endpoint:saque"),
                                      ("servico:enginex-payment", "consome", "endpoint:saque"),
                                      ("servico:enginex-payment", "publica", "evento:saque-pago"),
                                      ("servico:enginex-notify", "consome", "evento:saque-pago"),
                                      ("conceito:antifraude", "relacionado-a", "endpoint:saque")):
            self.kg("ligar", origem, tipo, destino, "--descricao", f"{origem} {tipo} {destino}")

    def change(self, nos=("endpoint:saque",), **extra):
        c = contrato(**extra)
        c["deltas"][0]["conteudo"]["nos"] = list(nos)
        self.criar(c)

    def test_dependencia_transitiva_com_caminho_e_razao(self):
        self.montar_grafo()
        self.change()
        r = servico.impacto_de(self.raiz, {"id": "limite-saque"})
        e = {x["id"]: x for x in r["entidades"]}
        self.assertEqual(r["revisao"], 1)
        self.assertEqual(e["endpoint:saque"]["grau"], "direto")
        consumidor = e["servico:enginex-payment"]
        self.assertEqual(consumidor["grau"], "transitivo")
        self.assertEqual(consumidor["caminho"][-2:], ["consome", "servico:enginex-payment"])
        self.assertIn("consome endpoint:saque", consumidor["motivo"])
        self.assertEqual(e["conceito:antifraude"]["grau"], "inferido")
        self.assertTrue(consumidor["fontes"])

    def test_profundidade_limita_e_declara_o_corte(self):
        self.montar_grafo()
        self.change()
        r = servico.impacto_de(self.raiz, {"id": "limite-saque", "profundidade": 1})
        ids = {x["id"] for x in r["entidades"]}
        self.assertIn("servico:enginex-payment", ids)
        self.assertNotIn("servico:enginex-notify", ids)
        self.assertTrue(r["truncado"])
        self.assertFalse(r["completo"])
        zero = servico.impacto_de(self.raiz, {"id": "limite-saque", "profundidade": 0})
        self.assertEqual([x["id"] for x in zero["entidades"]], ["endpoint:saque"])

    def test_grafo_incompleto_expoe_a_lacuna_sem_inventar_entidades(self):
        self.change(nos=())
        r = servico.impacto_de(self.raiz, {"id": "limite-saque"})
        self.assertEqual(r["entidades"], [])
        self.assertTrue(any(x["item"] == f"{CAP}#limite-diario" and "sem vínculo" in x["motivo"] for x in r["lacunas"]))
        self.assertIsNot(r["completo"], True)

    def test_fonte_ausente_e_lacuna_e_arquivo_compartilhado_e_inferencia(self):
        self.montar_grafo()
        c = contrato()
        c["deltas"][0]["conteudo"]["fontes"] = ["codigo:enginex-wallet:internal/futuro.go",
                                                "codigo:enginex-wallet:CLAUDE.md"]
        self.criar(c)
        r = servico.impacto_de(self.raiz, {"id": "limite-saque"})
        self.assertTrue(any("fonte ausente" in x["motivo"] for x in r["lacunas"]))
        self.assertEqual({x["grau"] for x in r["entidades"]}, {"inferido"})

    def test_leitura_de_impacto_nao_muda_nada(self):
        self.montar_grafo()
        self.change()
        antes = {p: p.read_bytes() for p in self.dados.rglob("*") if p.is_file()}
        servico.impacto_de(self.raiz, {"id": "limite-saque"})
        servico.conflitos(self.raiz, {"id": "limite-saque"})
        servico.conformidade_de(self.raiz, {"id": "limite-saque"})
        servico.drift(self.raiz)
        for p, conteudo_ in antes.items():
            if p.suffix != ".lock" and ".uso" not in p.parts:
                self.assertEqual(p.read_bytes(), conteudo_, p)


class ConflitoTest(NormasTeste):
    def test_remocao_contra_modificacao_sinaliza_ambas_e_impede_consolidar(self):
        self.completar()
        self.criar(contrato("altera", deltas=[delta_modificar()]))
        self.criar(contrato("remove", deltas=[{"id": "d1", "capacidade": CAP, "operacao": "remover",
                                               "requisito": "limite-diario", "motivo": "fim"}]))
        for cid in ("altera", "remove"):
            mudancas.propor(self.raiz, cid, 1, por="teste")
        for cid, outra in (("altera", "remove"), ("remove", "altera")):
            r = servico.conflitos(self.raiz, {"id": cid})
            self.assertTrue(r["bloqueada"])
            self.assertIn(("remocao-incompativel", [outra]), [(x["tipo"], x["outras"]) for x in r["conflitos"]])
            self.erro("CONFLITO_BLOQUEANTE", mudancas.aprovar, self.raiz, cid, 1, "Rafael", "ok", por="teste")
        self.assertEqual({c["id"]: c["conflitosBloqueantes"] for c in servico.listar(self.raiz)
                          if c["estado"] == "proposta"}, {"altera": 1, "remove": 1})

    def test_mesmo_arquivo_e_requisitos_diferentes_e_so_aviso(self):
        a = contrato("a")
        b = contrato("b", deltas=[{"id": "d1", "capacidade": CAP, "operacao": "adicionar", "requisito": "aviso",
                                   "nome": "Aviso", "conteudo": conteudo("O sistema DEVE avisar o usuário por email.")}])
        for c in (a, b):
            c["deltas"][0]["conteudo"]["fontes"] = [FONTE]
            self.criar(c)
            mudancas.propor(self.raiz, c["id"], 1, por="teste")
        r = servico.conflitos(self.raiz, {"id": "a"})
        self.assertFalse(r["bloqueada"])
        tipos = {x["tipo"]: x["gravidade"] for x in r["conflitos"]}
        self.assertEqual(tipos["sobreposicao-arquivos"], "aviso")
        self.assertNotIn("requisito-concorrente", tipos)
        self.aprovar_ja_proposta("a")

    def aprovar_ja_proposta(self, cid):
        mudancas.aprovar(self.raiz, cid, 1, "Rafael", "ok", por="teste")

    def test_identidade_duplicada_e_dependencia_removida(self):
        self.completar()
        base = {"capacidade": CAP, "operacao": "adicionar", "requisito": "aviso", "nome": "Aviso"}
        self.criar(contrato("a", deltas=[{"id": "d1", **base, "conteudo": conteudo(depende=[f"{CAP}#limite-diario"])}]))
        self.criar(contrato("b", deltas=[{"id": "d1", **base, "conteudo": conteudo()}]))
        self.criar(contrato("c", deltas=[{"id": "d1", "capacidade": CAP, "operacao": "remover",
                                          "requisito": "limite-diario", "motivo": "fim"}]))
        for cid in ("a", "b", "c"):
            mudancas.propor(self.raiz, cid, 1, por="teste")
        tipos = {x["tipo"] for x in servico.conflitos(self.raiz, {"id": "a"})["conflitos"] if x["bloqueia"]}
        self.assertEqual(tipos, {"identidade-duplicada", "dependencia-removida"})

    def test_rascunho_alheio_so_avisa(self):
        self.completar()
        self.criar(contrato("a", deltas=[delta_modificar()]))
        self.criar(contrato("rascunho", deltas=[delta_modificar(texto="O sistema DEVE outra coisa.")]))
        mudancas.propor(self.raiz, "a", 1, por="teste")
        self.assertFalse(servico.conflitos(self.raiz, {"id": "a"})["bloqueada"])
        self.aprovar_ja_proposta("a")

    def test_resolucao_registra_ator_e_vale_so_para_as_revisoes_avaliadas(self):
        self.completar()
        self.criar(contrato("a", deltas=[delta_modificar()]))
        self.criar(contrato("b", deltas=[delta_modificar(texto="O sistema DEVE outra coisa.")]))
        for cid in ("a", "b"):
            mudancas.propor(self.raiz, cid, 1, por="teste")
        cid = servico.conflitos(self.raiz, {"id": "a"})["conflitos"][0]["id"]
        mudancas.resolver_conflito(self.raiz, "a", cid, "a", "a primeiro", "Rafael", "pode ir a primeira",
                                   por="claude")
        res = servico.conflitos(self.raiz, {"id": "a"})["conflitos"][0]["resolucao"]
        self.assertEqual((res["por"], res["aprovadoPor"], res["precedente"]), ("claude", "Rafael", "a"))
        self.assertFalse(servico.conflitos(self.raiz, {"id": "a"})["bloqueada"])
        self.assertTrue(servico.conflitos(self.raiz, {"id": "b"})["bloqueada"])
        novo = contrato("b", deltas=[delta_modificar(texto="O sistema DEVE ainda outra coisa.")])
        servico.revisar(self.raiz, self.p(id="b", contrato=novo, revisao=1))
        servico.publicar_canvas(self.raiz, self.p(id="b", revisao=2))
        mudancas.propor(self.raiz, "b", 2, por="teste")
        self.assertTrue(servico.conflitos(self.raiz, {"id": "a"})["bloqueada"], "a revisão nova pede nova resolução")


class ConformidadeTest(NormasTeste):
    def preparar(self, concluir=True):
        self.criar()
        self.iniciar()
        if concluir:
            mudancas.atualizar_tarefa(self.raiz, "limite-saque", "1.1", "concluida", 1, por="teste")

    def estado_cenario(self):
        return servico.conformidade_de(self.raiz, {"id": "limite-saque"})["cenarios"][0]

    def test_tarefa_concluida_sem_evidencia_fica_nao_verificado(self):
        self.preparar()
        self.assertEqual(self.estado_cenario()["estado"], "nao-verificado")
        self.erro("VERIFICACAO_REPROVADA", mudancas.verificar, self.raiz, "limite-saque", 1, por="teste")

    def test_teste_que_falha_impede_verificar_e_arquivar_ate_passar(self):
        self.preparar()
        self.evidencia(resultado="falhou")
        self.assertEqual(self.estado_cenario()["estado"], "falhou")
        self.erro("VERIFICACAO_REPROVADA", mudancas.verificar, self.raiz, "limite-saque", 1, por="teste")
        self.erro("TRANSICAO_INVALIDA", mudancas.arquivar, self.raiz, "limite-saque", 1, por="teste")
        self.evidencia()
        self.arquivar()

    def test_outro_ambiente_nao_apaga_a_falha(self):
        self.preparar()
        self.evidencia(resultado="falhou", ambiente="ci")
        self.evidencia(ambiente="local")
        self.assertEqual(self.estado_cenario()["estado"], "falhou")

    def test_fonte_mudou_desatualiza_e_bloqueia_o_arquivo(self):
        self.preparar()
        self.evidencia()
        mudancas.verificar(self.raiz, "limite-saque", 1, por="teste")
        arquivo = self.tmp / CODIGO
        arquivo.write_text(arquivo.read_text().replace("ErrKYCPendente", "ErrOutro"))
        linha = self.estado_cenario()
        self.assertEqual(linha["estado"], "desatualizado")
        self.assertIn("alterada", linha["motivo"])
        self.assertTrue(servico.listar(self.raiz)[0]["verificacaoDesatualizada"])
        self.assertTrue(servico.obter(self.raiz, {"id": "limite-saque"})["verificacaoDesatualizada"])
        self.assertTrue(servico.visao(self.raiz, "limite-saque")["verificacaoDesatualizada"])
        self.erro("VERIFICACAO_REPROVADA", mudancas.arquivar, self.raiz, "limite-saque", 1, por="teste")
        self.assertEqual(self.estado()["estado"], "em-implementacao")
        self.assertFalse((self.dados / "specs").exists())
        self.evidencia()
        self.arquivar()

    def test_evidencia_de_revisao_anterior_fica_desatualizada(self):
        self.preparar()
        self.evidencia()
        novo = contrato()
        novo["objetivo"] = "Objetivo novo."
        servico.revisar(self.raiz, self.p(id="limite-saque", contrato=novo, revisao=1))
        self.assertEqual(self.estado_cenario()["estado"], "desatualizado")

    def test_excecao_exige_justificativa_e_pessoa_e_nao_vira_prova(self):
        self.preparar()
        base = {"cenario": REF, "tipo": "excecao"}
        for dados, codigo in (({**base}, "EVIDENCIA_INCOMPLETA"),
                              ({**base, "justificativa": "sem ambiente"}, "APROVACAO_HUMANA_AUSENTE"),
                              ({**base, "justificativa": "x", "aprovadoPor": "claude", "confirmacao": "ok"},
                               "APROVACAO_NAO_HUMANA")):
            self.erro(codigo, mudancas.registrar_evidencia, self.raiz, "limite-saque", 1, dados, por="claude")
        mudancas.registrar_evidencia(self.raiz, "limite-saque", 1, {
            **base, "justificativa": "depende do banco de produção", "aprovadoPor": "Rafael",
            "confirmacao": "aceito sem teste"}, por="claude")
        linha = self.estado_cenario()
        self.assertEqual(linha["estado"], "nao-verificado")
        self.assertEqual(linha["excecao"]["aprovadoPor"], "Rafael")
        r = mudancas.verificar(self.raiz, "limite-saque", 1, por="teste")
        self.assertEqual((r["matriz"]["resumo"]["excecoes"], r["matriz"]["resumo"]["aprovado"]), (1, 0))

    def test_excecao_nao_encobre_falha(self):
        self.preparar()
        self.evidencia(resultado="falhou")
        mudancas.registrar_evidencia(self.raiz, "limite-saque", 1, {
            "cenario": REF, "tipo": "excecao", "justificativa": "x", "aprovadoPor": "Rafael", "confirmacao": "ok"},
            por="teste")
        self.erro("VERIFICACAO_REPROVADA", mudancas.verificar, self.raiz, "limite-saque", 1, por="teste")

    def test_evidencia_incompleta_ou_fora_do_cenario(self):
        self.preparar()
        base = {"cenario": REF, "tipo": "teste", "resultado": "aprovado", "ambiente": "local", "comando": "x",
                "fontes": [FONTE]}
        for troca, codigo in (({"comando": None}, "EVIDENCIA_INCOMPLETA"), ({"ambiente": None}, "EVIDENCIA_INCOMPLETA"),
                              ({"fontes": []}, "EVIDENCIA_INCOMPLETA"), ({"cenario": "x#y#z"}, "CENARIO_NAO_APLICAVEL"),
                              ({"fontes": ["codigo:enginex-wallet:nao-existe.go"]}, "EVIDENCIA_FONTE_INVALIDA"),
                              ({"tipo": "inspecao"}, "EVIDENCIA_INCOMPLETA"),
                              ({"resultado": "talvez"}, "EVIDENCIA_INVALIDA")):
            dados = {k: v for k, v in {**base, **troca}.items() if v is not None}
            self.erro(codigo, mudancas.registrar_evidencia, self.raiz, "limite-saque", 1, dados, por="teste")
        ev = self.evidencia()["evidencia"]
        self.assertEqual((ev["revisao"], ev["origem"], bool(ev["fontes"][0]["hash"])), (1, "declarado", True))

    def test_comando_so_roda_dentro_do_workspace_e_oculta_segredo(self):
        import sys
        from kglib.normas import conformidade

        self.erro("CAMINHO_INVALIDO", conformidade.executar, self.raiz, ["true"], "../..")
        r = conformidade.executar(self.raiz, [sys.executable, "-c",
                                              f"print('token={TOKEN_FALSO}')"])
        self.assertNotIn("ghp_abc", r["saida"])
        self.assertEqual(conformidade.executar(self.raiz, ["comando-que-nao-existe"])["resultado"], "falhou")


class DriftTest(NormasTeste):
    def test_mudanca_fora_da_change_sinaliza_e_conserva_o_requisito(self):
        c = contrato()
        c["deltas"][0]["conteudo"].update(nos=[REGRA], fontes=[FONTE])
        self.completar(c)
        self.assertEqual(servico.drift(self.raiz)["achados"], [])
        spec = (self.dados / "specs" / "saque" / "limite.toon").read_bytes()
        arquivo = self.tmp / CODIGO
        arquivo.write_text(arquivo.read_text().replace("Aprovado", "Liberado"))
        r = servico.drift(self.raiz, self.p(registrar=True))
        achado = next(a for a in r["achados"] if a["tipo"] == "divergencia")
        self.assertEqual((achado["requisito"], achado["situacao"]), (f"{CAP}#limite-diario", "alterada"))
        self.assertIn("limite-saque", achado["contexto"])
        self.assertIn("Change", achado["acao"])
        self.assertEqual((self.dados / "specs" / "saque" / "limite.toon").read_bytes(), spec)
        self.assertTrue(json.loads((self.dados / "normativo" / "drift.json").read_text())["achados"])

    def test_requisito_sem_rastreio_e_listado(self):
        self.criar()
        self.iniciar()
        mudancas.atualizar_tarefa(self.raiz, "limite-saque", "1.1", "concluida", 1, por="teste")
        mudancas.registrar_evidencia(self.raiz, "limite-saque", 1, {
            "cenario": REF, "tipo": "excecao", "justificativa": "x", "aprovadoPor": "Rafael", "confirmacao": "ok"},
            por="teste")
        self.arquivar()
        self.assertEqual(servico.drift(self.raiz)["semRastreio"], [f"{CAP}#limite-diario"])


if __name__ == "__main__":
    unittest.main()
