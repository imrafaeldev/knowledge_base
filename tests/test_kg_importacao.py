"""Migração do OpenSpec (spec kg-openspec-migration) e gate da fase 0."""

import json
import shutil
import unittest
from unittest.mock import patch

from kg_apoio import RAIZ_REAL
from normas_apoio import TOKEN_FALSO, NormasTeste, contrato, conteudo

from kglib.normas import cutover, importacao, modelo, mudancas, servico

FIXTURE = RAIZ_REAL / "tests" / "fixtures" / "openspec"


class ImportacaoTeste(NormasTeste):
    def setUp(self):
        super().setUp()
        self.origem = self.tmp / "openspec"
        shutil.copytree(FIXTURE, self.origem)

    def retrato(self):
        return {p.relative_to(self.tmp).as_posix(): p.read_bytes() for p in self.tmp.rglob("*")
                if p.is_file() and not p.name.endswith(".lock")}

    def aplicar(self, **kw):
        return importacao.aplicar(self.raiz, self.origem, por="teste", **kw)

    def editar(self, relativo, de, para):
        p = self.origem / relativo
        texto = p.read_text(encoding="utf-8")
        self.assertIn(de, texto)
        p.write_text(texto.replace(de, para), encoding="utf-8")


class SimulacaoTest(ImportacaoTeste):
    def test_dry_run_conta_mapeia_e_aponta_lacunas_sem_escrever(self):
        antes = self.retrato()
        r = importacao.simular(self.raiz, self.origem)
        self.assertEqual(self.retrato(), antes)
        c = r["contagens"]
        self.assertEqual((c["capacidades"], c["requisitos"], c["cenarios"]), (2, 3, 3))
        self.assertEqual((c["changesAtivas"], c["changesArquivadas"], c["tarefas"], c["tarefasConcluidas"]),
                         (1, 1, 5, 3))
        self.assertTrue(r["aplicavel"], r["erros"])
        tipos = {x["tipo"] for x in r["lacunas"]}
        self.assertTrue({"conteudo-nao-mapeado", "requisito-sem-cenario", "arquivo-nao-mapeado",
                         "cenario-omitido-na-modificacao"} <= tipos, tipos)
        self.assertFalse([x for x in r["lacunas"] if "Controla o acesso" in x["texto"]], "o propósito é aproveitado")
        solta = next(x for x in r["lacunas"] if "Tabela solta" in x["texto"])
        self.assertTrue(solta["arquivo"].endswith("spec.md") and solta["linha"] > 1)

    def test_comando_de_cli(self):
        antes = self.retrato()
        r = self.kg("migrar", "openspec", "--origem", str(self.origem))
        self.assertIn("simulação", r.stdout)
        self.assertIn("requisitos=3", r.stdout)
        self.assertEqual(self.retrato(), antes)


class AplicacaoTest(ImportacaoTeste):
    def test_capacidade_aninhada_preserva_identidade_e_estrutura(self):
        self.aplicar()
        specs = {s["capacidade"]: s for s in servico.spec_listar(self.raiz)["specs"]}
        self.assertEqual(set(specs), {"autenticacao", "plataforma/pagamentos/estorno"})
        self.assertTrue((self.dados / "specs" / "plataforma" / "pagamentos" / "estorno.toon").is_file())
        r = servico.spec_obter(self.raiz, {"capacidade": "plataforma/pagamentos/estorno",
                                           "requisito": "estorno-apos-recusa"})
        self.assertEqual(r["cenarios"][0]["passos"],
                         ["WHEN o PSP recusa o saque", "THEN o valor volta ao saldo", "AND o usuário é avisado"])

    def test_originais_preservados_byte_a_byte(self):
        r = self.aplicar()
        copia = self.dados / "importacao" / "origem" / r["snapshot"][7:23]
        for p in self.origem.rglob("*"):
            if p.is_file():
                self.assertEqual((copia / p.relative_to(self.origem)).read_bytes(), p.read_bytes(), p)
        self.assertEqual(self.retrato_origem(), {p.relative_to(FIXTURE).as_posix(): p.read_bytes()
                                                 for p in FIXTURE.rglob("*") if p.is_file()})

    def retrato_origem(self):
        return {p.relative_to(self.origem).as_posix(): p.read_bytes() for p in self.origem.rglob("*") if p.is_file()}

    def test_historico_sem_prova_nao_vira_conformidade_nem_aprovacao(self):
        self.aplicar()
        e = self.estado("2026-01-10-add-login")
        self.assertEqual((e["estado"], e["aprovacao"], e["verificacao"], e["evidencias"]), ("arquivada", None, None, []))
        self.assertEqual(e["importada"]["conformidade"], "desconhecida")
        self.assertEqual(e["tarefas"]["1.1"]["evidencia"], "desconhecida")
        m = servico.conformidade_de(self.raiz, {"id": "2026-01-10-add-login"})
        self.assertEqual({c["estado"] for c in m["cenarios"]}, {"nao-verificado"})
        ativa = self.estado("endurecer-login")
        self.assertEqual((ativa["estado"], ativa["aprovacao"]), ("rascunho", None))
        self.assertEqual([t["status"] for t in ativa["tarefas"].values()].count("concluida"), 1)

    def test_contrato_toon_e_canvas_gerados_sem_inventar(self):
        self.aplicar()
        v = servico.obter(self.raiz, {"id": "endurecer-login"})["contrato"]
        self.assertEqual(v["escopo"], ["Bloquear a conta após cinco falhas.", "Renomear o requisito de sessão."])
        self.assertEqual([d["titulo"] for d in v["decisoes"]], ["Contador por conta."])
        self.assertEqual(v["naoObjetivos"], ["Autenticação por dois fatores"])
        self.assertEqual({d["operacao"] for d in v["deltas"]}, {"adicionar", "modificar", "renomear"})
        self.assertTrue(all(not t["depende"] and not t["escopo"] for t in v["tarefas"]))
        self.assertEqual(servico.listar(self.raiz)[-1]["apresentacao"], "atual")
        texto = json.dumps(servico.visao(self.raiz, "endurecer-login"), ensure_ascii=False)
        self.assertIn("revisão humana", texto)
        sem = servico.obter(self.raiz, {"id": "2026-01-10-add-login"})["contrato"]
        self.assertEqual(sem["naoObjetivos"], [])
        validacao = servico.validar(self.raiz, {"id": "endurecer-login"})
        self.assertFalse(validacao["pronta"], "cenário omitido e tarefas sem nível exigem revisão")

    def test_reimportar_o_mesmo_snapshot_nao_duplica(self):
        self.aplicar()
        antes = self.retrato()
        r = self.aplicar()
        self.assertEqual((r["mudou"], r["acoes"]), (False, []))
        self.assertEqual(self.retrato(), antes)
        self.assertEqual(len(servico.listar(self.raiz)), 2)

    def test_origem_atualizada_atualiza_sem_conflito_e_mantem_o_id(self):
        self.aplicar()
        self.editar("specs/autenticacao/spec.md", "validar a senha", "validar a senha e o bloqueio")
        r = self.aplicar()
        self.assertEqual([(a["tipo"], a["acao"]) for a in r["acoes"]], [("requisito", "atualizar")])
        s = servico.spec_obter(self.raiz, {"capacidade": "autenticacao"})
        self.assertEqual((s["revisao"], len(s["requisitos"])), (2, 2))

    def nativa(self):
        c = contrato("nativa", deltas=[{"id": "d1", "capacidade": "autenticacao", "operacao": "modificar",
                                        "requisito": "login-com-senha", "conteudo": conteudo(
                                            "O sistema DEVE validar a senha no kg.",
                                            [{"id": "senha-correta", "nome": "Senha correta",
                                              "passos": ["WHEN a senha confere", "THEN entra"]}])}])
        c["deltas"][0]["cenariosRemovidos"] = ["senha-errada"]
        self.completar(c)

    def test_requisito_modificado_nativamente_exige_resolucao(self):
        self.aplicar()
        self.nativa()
        r = importacao.simular(self.raiz, self.origem)
        conflito = next(x for x in r["conflitos"] if x["tipo"] == "modificado-nativamente")
        self.assertFalse(r["aplicavel"])
        antes = self.retrato()
        e = self.erro("IMPORTACAO_EM_CONFLITO", self.aplicar)
        self.assertEqual(e.extra["conflitos"][0]["chave"], conflito["chave"])
        self.assertEqual(self.retrato(), antes, "nada é sobrescrito em silêncio")
        self.aplicar(resolucoes={conflito["chave"]: "manter"})
        texto = servico.spec_obter(self.raiz, {"capacidade": "autenticacao"})
        self.assertIn("no kg", texto["requisitos"][0]["enunciado"])
        self.assertTrue(importacao.simular(self.raiz, self.origem)["aplicavel"], "a resolução é lembrada")
        self.editar("specs/autenticacao/spec.md", "validar a senha", "validar a senha de novo")
        self.erro("IMPORTACAO_EM_CONFLITO", self.aplicar)
        self.aplicar(resolucoes={conflito["chave"]: "origem"})
        self.assertIn("de novo", servico.spec_obter(self.raiz, {"capacidade": "autenticacao"})["requisitos"][0]
                      ["enunciado"])

    def test_change_importada_e_modificada_exige_resolucao_se_a_origem_mudar(self):
        self.aplicar()
        v = servico.obter(self.raiz, {"id": "endurecer-login"})["contrato"]
        v["objetivo"] = "Objetivo revisto no kg."
        for d in v["deltas"]:
            if d["operacao"] == "modificar":
                d["cenariosRemovidos"] = ["senha-errada"]
        servico.revisar(self.raiz, self.p(id="endurecer-login", contrato=v, revisao=1))
        self.editar("changes/endurecer-login/tasks.md", "- [ ] 1.2", "- [x] 1.2")
        e = self.erro("IMPORTACAO_EM_CONFLITO", self.aplicar)
        self.aplicar(resolucoes={e.extra["conflitos"][0]["chave"]: "manter"})
        self.assertEqual(servico.obter(self.raiz, {"id": "endurecer-login"})["contrato"]["objetivo"],
                         "Objetivo revisto no kg.")

    def test_backup_e_reversao(self):
        antes = self.retrato()
        r = self.aplicar()
        self.editar("specs/autenticacao/spec.md", "validar a senha", "validar muito a senha")
        r2 = self.aplicar()
        importacao.reverter(self.raiz, r2["id"], por="teste")
        self.assertNotIn("muito", (self.dados / "specs" / "autenticacao.toon").read_text())
        importacao.reverter(self.raiz, r["id"], por="teste")
        self.assertEqual(servico.listar(self.raiz), [])
        self.assertEqual(servico.spec_listar(self.raiz)["specs"], [])
        self.assertTrue(importacao.reverter(self.raiz, r["id"], por="teste")["jaRevertida"])
        for caminho, dados in antes.items():
            if not caminho.startswith("openspec/"):
                self.assertEqual((self.tmp / caminho).read_bytes(), dados, caminho)

    def test_reversao_recusa_se_algo_mudou_depois(self):
        r = self.aplicar()
        self.nativa()
        e = self.erro("DADOS_MUDARAM", importacao.reverter, self.raiz, r["id"], por="teste")
        self.assertIn("specs/autenticacao.toon", e.mensagem)

    def test_segredo_na_origem_bloqueia(self):
        self.editar("specs/autenticacao/spec.md", "## Requirements",
                    f"token={TOKEN_FALSO}\n\n## Requirements")
        e = self.erro("IMPORTACAO_COM_ERROS", self.aplicar)
        self.assertNotIn("ghp_abc", json.dumps(e.como_dict()))
        self.assertFalse((self.dados / "specs").exists())

    def test_conferencia_independente_bate_e_detecta_origem_mudada(self):
        self.aplicar()
        r = importacao.conferir(self.raiz, self.origem)
        self.assertEqual((r["diferencas"], r["confere"], r["mesmoSnapshot"]), ({}, True, True))
        self.editar("specs/autenticacao/spec.md", "## Requirements",
                    "## Requirements\n\n### Requirement: Novo\nO sistema DEVE x.\n")
        r = importacao.conferir(self.raiz, self.origem)
        self.assertEqual((r["confere"], r["mesmoSnapshot"]), (False, False))


class CutoverTest(ImportacaoTeste):
    def completar_fase(self):
        from kglib.harness import config

        self.aplicar()
        for i, cid in enumerate(cutover.PREDECESSORAS + (cutover.MIGRACAO,)):
            c = contrato(cid, deltas=[{"id": "d1", "capacidade": f"fase0/{cid}", "operacao": "adicionar",
                                       "requisito": "r", "nome": "R", "conteudo": conteudo()}])
            self.completar(c)
        self.harnesses_falsos()
        for h in ("claude", "codex", "opencode"):
            config.salvar(h, self.perfil(h), diretorio=self.raiz)
        for h in ("claude", "codex", "opencode"):
            for item in cutover.FLUXOS + cutover.REQUISITOS_E2E:
                cutover.registrar_e2e(self.raiz, h, item, "ok", "execução de teste", por="teste")

    def test_sem_os_gates_nao_ha_cutover_e_o_openspec_continua(self):
        self.aplicar()
        r = cutover.situacao(self.raiz, self.origem)
        self.assertFalse(r["prontoParaAprovacao"])
        self.assertEqual(r["autoridade"], "openspec")
        self.erro("CUTOVER_BLOQUEADO", cutover.aprovar, self.raiz, "Rafael", "aprovo", self.origem, "teste")
        self.assertEqual(servico.spec_listar(self.raiz)["autoridade"], "em-transicao")

    def test_harness_incompleto_mantem_a_fase_incompleta(self):
        self.completar_fase()
        cutover.registrar_e2e(self.raiz, "codex", "apply", "falhou", "delegação não escolheu o papel", por="teste")
        r = cutover.situacao(self.raiz, self.origem)
        self.assertFalse(r["fase0Concluida"])
        gate = next(g for g in r["gates"] if g["gate"] == "e2e-codex")
        self.assertEqual(gate["faltas"], ["apply: falhou"])
        self.erro("CUTOVER_BLOQUEADO", cutover.aprovar, self.raiz, "Rafael", "aprovo", self.origem, "teste")

    def test_cutover_exige_pessoa_e_pode_ser_revertido_sem_remover_nada(self):
        self.completar_fase()
        r = cutover.situacao(self.raiz, self.origem)
        self.assertTrue(r["prontoParaAprovacao"], r["gates"])
        self.assertFalse(r["fase0Concluida"], "sem aprovação humana não conclui")
        self.erro("APROVACAO_NAO_HUMANA", cutover.aprovar, self.raiz, "claude", "ok", self.origem, "claude")
        arquivos = sorted(p for p in self.origem.rglob("*"))
        cutover.aprovar(self.raiz, "Rafael", "aprovo o cutover", self.origem, "claude")
        self.assertTrue(cutover.situacao(self.raiz, self.origem)["fase0Concluida"])
        self.assertEqual(servico.spec_listar(self.raiz)["autoridade"], "kg")
        self.assertEqual(sorted(p for p in self.origem.rglob("*")), arquivos)
        cutover.reverter(self.raiz, "voltar", por="teste")
        self.assertEqual(servico.spec_listar(self.raiz)["autoridade"], "em-transicao")

    def test_changes_apenas_importadas_nao_contam_como_verificadas(self):
        self.aplicar()
        shutil.copytree(self.dados / "changes" / "2026-01-10-add-login", self.tmp / "x")
        faltas = cutover.situacao(self.raiz, self.origem)["gates"][0]["faltas"]
        self.assertEqual(len(faltas), 6)


class RepositorioRealTest(NormasTeste):
    """Dogfooding sobre uma cópia descartável do OpenSpec do próprio kg."""

    def test_importa_o_openspec_do_kg_sem_perder_requisitos_cenarios_ou_tarefas(self):
        origem = self.tmp / "openspec"
        shutil.copytree(RAIZ_REAL / "openspec", origem)
        simulado = importacao.simular(self.raiz, origem)
        self.assertEqual(simulado["erros"], [])
        self.assertTrue(simulado["aplicavel"], simulado["conflitos"])
        r = importacao.aplicar(self.raiz, origem, por="teste")
        c = importacao.conferir(self.raiz, origem)
        self.assertEqual(c["diferencas"], {}, c)
        self.assertGreater(c["kg"]["requisitos"], 50)
        self.assertEqual(importacao.aplicar(self.raiz, origem, por="teste")["mudou"], False)
        for resumo in servico.listar(self.raiz):
            self.assertEqual(resumo["apresentacao"], "atual", resumo["id"])
        for cid in cutover.PREDECESSORAS + (cutover.MIGRACAO,):
            self.assertTrue((self.dados / "changes" / cid / "change.toon").is_file())
            self.assertTrue(servico.visao(self.raiz, cid)["canvas"]["secoes"])
        self.assertTrue(r["id"])


if __name__ == "__main__":
    unittest.main()
