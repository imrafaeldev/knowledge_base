"""Orquestração (spec kg-agent-orchestration) com adapters reais sobre executáveis falsos."""

import json
import os
from pathlib import Path
import unittest
from unittest.mock import patch

from normas_apoio import CAP, FONTE, NormasTeste, contrato

from kglib.harness import adaptadores, config
from kglib.normas import classificacao, mudancas, orquestracao, servico

SIMPLES = {"criterios": {"risco": 0, "alcance": 0}, "justificativa": "ajuste local e reversível"}
COMPLEXO = {"criterios": {"concorrencia": 3, "criticidade": 3}, "justificativa": "transação crítica concorrente"}


class ClassificacaoTest(unittest.TestCase):
    def test_rubrica_por_risco_e_estrutura(self):
        for criterios, nivel in (({}, "simples"), ({"risco": 1, "ambiguidade": 1}, "simples"),
                                 ({"alcance": 1}, "medio"), ({"risco": 1, "testabilidade": 2}, "medio"),
                                 ({"alcance": 2}, "alto"), ({"risco": 2}, "alto"), ({"ambiguidade": 3}, "alto"),
                                 ({"concorrencia": 2}, "complexo"), ({"criticidade": 3}, "complexo"),
                                 ({"risco": 3}, "complexo")):
            with self.subTest(criterios=criterios):
                self.assertEqual(classificacao.sugerir(criterios)[0], nivel)

    def test_o_texto_nao_influencia_e_orquestrador_nao_e_nivel(self):
        curto = classificacao.classificar({"criterios": {"concorrencia": 3}, "justificativa": "trava"})
        longo = classificacao.classificar({"criterios": {}, "justificativa": "muito texto " * 80})
        self.assertEqual((curto["nivel"], longo["nivel"]), ("complexo", "simples"))
        from kglib import ErroKG
        for ruim in ({"nivel": "orquestrador", "justificativa": "x"}, {"nivel": "alto"},
                     {"criterios": {"risco": 4}, "justificativa": "x"}, {"criterios": {"tamanho": 1}, "justificativa": "x"}):
            with self.assertRaises(ErroKG):
                classificacao.classificar(ruim)
        r = classificacao.classificar({"criterios": {"risco": 3}, "nivel": "alto", "justificativa": "há rollback"})
        self.assertEqual((r["nivel"], r["sugerido"]), ("alto", "complexo"))


class OrquestracaoTeste(NormasTeste):
    def setUp(self):
        super().setUp()
        self.harnesses_falsos()
        self.confiar_no_workspace()
        for h in ("claude", "codex", "opencode"):
            config.salvar(h, self.perfil(h, simples=dict(self.perfil(h)["simples"], **({
                "claude": {"modelo": "haiku", "esforco": "high"},
                "codex": {"modelo": "gpt-mini", "esforco": "low"},
                "opencode": {"provedor": "prov-b", "modelo": "m-pequeno", "esforco": "low"}}[h]))),
                diretorio=self.raiz)
            adaptadores.aplicar(h, None, "projeto", self.raiz)

    def confiar_no_workspace(self):
        config_codex = Path(os.environ["HOME"]) / ".codex" / "config.toml"
        config_codex.write_text(f'[projects.{json.dumps(str(self.raiz.resolve()))}]\ntrust_level = "trusted"\n')

    def preparar(self, tarefas=None, classes=None, iniciar=True):
        tarefas = tarefas or [
            {"id": "ajuste", "titulo": "Ajustar mensagem de log", "escopo": ["src/log"]},
            {"id": "critica", "titulo": "Transação de débito", "escopo": ["src/ledger"]},
            {"id": "depois", "titulo": "Documentar regra", "depende": ["critica"], "escopo": ["docs/regra.md"]}]
        classes = classes or {"ajuste": SIMPLES, "critica": COMPLEXO, "depois": SIMPLES}
        self.criar(contrato(tarefas=tarefas), classes)
        if iniciar:
            self.iniciar()

    def plano(self, harness="claude"):
        return orquestracao.plano(self.raiz, "limite-saque", harness)

    def despachar(self, tid, harness="claude", sessao="s-teste", **kw):
        return orquestracao.despachar(self.raiz, "limite-saque", tid, harness, self.revisao(), por="orq",
                                      sessao=sessao, **kw)

    def resultado(self, d, situacao="concluida", **kw):
        return orquestracao.resultado(self.raiz, "limite-saque", d["tarefa"], d["lease"], situacao, por="orq", **kw)

    def op(self, tid):
        return self.estado()["tarefas"][tid]


class DelegacaoTest(OrquestracaoTeste):
    def test_niveis_independentes_visiveis_no_canvas(self):
        self.preparar()
        self.assertEqual((self.op("ajuste")["nivel"], self.op("critica")["nivel"]), ("simples", "complexo"))
        texto = json.dumps(servico.visao(self.raiz, "limite-saque")["canvas"], ensure_ascii=False)
        self.assertIn("transação crítica concorrente", texto)
        self.assertIn("ajuste local e reversível", texto)

    def test_modelos_distintos_em_cada_harness(self):
        self.preparar()
        for harness in ("claude", "codex", "opencode"):
            with self.subTest(harness=harness):
                p = self.plano(harness)
                prontas = {x["tarefa"]: x for x in p["prontas"]}
                self.assertEqual(set(prontas), {"ajuste", "critica"})
                self.assertEqual(prontas["ajuste"]["agente"], "kg-simples")
                self.assertEqual(prontas["critica"]["agente"], "kg-complexo")
                self.assertNotEqual(prontas["ajuste"]["perfil"]["modelo"], prontas["critica"]["perfil"]["modelo"])
                self.assertIn("kg-complexo", prontas["critica"]["comoDelegar"])

    def test_opencode_manda_repetir_o_modelo_e_a_variante_do_perfil(self):
        self.preparar()
        prontas = {x["tarefa"]: x["comoDelegar"] for x in self.plano("opencode")["prontas"]}
        self.assertIn("model='prov-b/m-pequeno#low'", prontas["ajuste"])
        self.assertIn("model='prov-a/m-grande#high'", prontas["critica"])
        self.assertIn("model='prov-a/m-grande#high'", self.despachar("critica", "opencode")["comoDelegar"])

    def test_dependencia_pendente_nao_e_delegada(self):
        self.preparar()
        p = self.plano()
        self.assertEqual([x for x in p["bloqueadas"] if x["tarefa"] == "depois"][0]["motivo"], "depende de: critica")
        self.erro("TAREFA_NAO_DELEGAVEL", self.despachar, "depois")
        self.resultado(self.despachar("critica"))
        self.assertIn("depois", [x["tarefa"] for x in self.plano()["prontas"]])

    def test_sem_aprovacao_nada_e_delegado(self):
        self.preparar(iniciar=False)
        self.assertIn("aprove", self.plano()["bloqueio"])
        self.erro("DELEGACAO_BLOQUEADA", self.despachar, "ajuste")

    def test_escopo_em_comum_ou_ausente_serializa(self):
        self.preparar([{"id": "a", "titulo": "A", "escopo": ["src/app"]},
                       {"id": "b", "titulo": "B", "escopo": ["src/app/log.py"]},
                       {"id": "c", "titulo": "C", "escopo": ["src/outro"]},
                       {"id": "d", "titulo": "D"}], {k: SIMPLES for k in "abcd"})
        config.salvar("claude", None, paralelismo=4)
        p = self.plano()
        self.assertEqual([x["tarefa"] for x in p["prontas"]], ["a", "c"])
        d = self.despachar("a")
        self.erro("TAREFA_NAO_DELEGAVEL", self.despachar, "b")
        self.erro("TAREFA_NAO_DELEGAVEL", self.despachar, "d")
        self.resultado(d)
        self.assertIn("b", [x["tarefa"] for x in self.plano()["prontas"]])

    def test_colisao_de_escopos(self):
        colide = orquestracao.escopos_colidem
        for a, b, esperado in ((["src/a"], ["src/ab"], False), (["src/a"], ["src/a/x.py"], True),
                               (["src/*.py"], ["src/x.py"], True), (["src/*.py"], ["docs/x.md"], False),
                               (["src/a/**"], ["src/a/b/c"], True), (["./src/a/"], ["src/a"], True),
                               ([], ["x"], True), (["a/*"], ["b/*"], False)):
            with self.subTest(a=a, b=b):
                self.assertEqual(colide(a, b), esperado)
                self.assertEqual(colide(b, a), esperado)

    def test_paralelismo_limita(self):
        self.preparar()
        config.salvar("claude", None, paralelismo=1)
        p = self.plano()
        self.assertEqual(len(p["prontas"]), 1)
        self.despachar("critica")
        self.erro("TAREFA_NAO_DELEGAVEL", self.despachar, "ajuste")

    def test_despacho_idempotente_na_sessao_e_exclusivo_entre_sessoes(self):
        self.preparar()
        a = self.despachar("ajuste")
        b = self.despachar("ajuste")
        self.assertEqual((b["lease"], b["jaDespachada"]), (a["lease"], True))
        self.erro("TAREFA_DESPACHADA", self.despachar, "ajuste", sessao="s-outra")
        self.erro("TAREFA_DESPACHADA", mudancas.atualizar_tarefa, self.raiz, "limite-saque", "ajuste", "concluida", 1,
                  por="teste")
        self.assertEqual(len(self.op("ajuste").get("tentativas", [])), 0)

    def test_pacote_leva_contexto_minimo(self):
        self.preparar()
        d = self.despachar("critica")
        p = d["pacote"]
        self.assertEqual((p["revisao"], p["tarefa"]["id"], p["cenarios"][0]["ref"]),
                         (1, "critica", f"{CAP}#limite-diario#acima-do-limite"))
        self.assertNotIn("tarefas", p)

    def test_delegacao_incompativel_bloqueia_sem_substituir(self):
        self.preparar()
        agente = self.raiz / ".claude" / "agents" / "kg-complexo.md"
        original = agente.read_text()
        agente.write_text(original.replace("model: sonnet", "model: haiku"))
        e = self.erro("DELEGACAO_INCOMPATIVEL", self.despachar, "critica")
        self.assertIn("difere do perfil", e.mensagem)
        agente.unlink()
        p = self.plano()
        self.assertEqual([x["tarefa"] for x in p["prontas"]], ["ajuste"])
        self.assertIn("não instalado", [x for x in p["bloqueadas"] if x["tarefa"] == "critica"][0]["motivo"])
        for f in (self.raiz / ".claude" / "agents").glob("kg-*"):
            f.unlink()
        p = self.plano()
        self.assertEqual(p["prontas"], [])
        self.assertIn("delegação incompatível", p["bloqueio"])

    def test_codex_sem_confianca_no_projeto_bloqueia(self):
        self.preparar()
        (Path(os.environ["HOME"]) / ".codex" / "config.toml").unlink()
        p = self.plano("codex")
        self.assertEqual(p["prontas"], [])
        self.assertIn("não é confiável", p["bloqueio"])
        aviso = adaptadores.preview("codex", None, "projeto", self.raiz)["avisos"]
        self.assertTrue(any("confiável" in a for a in aviso))
        adaptadores.aplicar("codex", None, "usuario")
        self.assertEqual(len(self.plano("codex")["prontas"]), 2, "no escopo do usuário o Codex carrega")

    def test_harness_ausente_ou_sem_perfil(self):
        self.preparar()
        with patch.object(orquestracao.capacidades, "descobrir", return_value={
                "harness": "claude", "instalado": False, "provedores": []}):
            self.assertIn("não está instalado", self.plano()["bloqueio"])
        config.salvar("codex", {"complexo": None})
        p = self.plano("codex")
        self.assertIn("sem perfil", [x for x in p["bloqueadas"] if x["tarefa"] == "critica"][0]["motivo"])

    def test_configuracao_efetiva_registrada_confirmada_parcial_ou_desconhecida(self):
        self.preparar()
        d = self.despachar("ajuste")
        r = self.resultado(d, configuracao={"modelo": "claude-haiku-5-5", "fonte": "modelUsage"})
        self.assertEqual(r["configuracaoEfetiva"]["situacao"], "parcial")
        d = self.despachar("critica")
        r = self.resultado(d)
        self.assertEqual(r["configuracaoEfetiva"]["situacao"], "nao-confirmada")
        self.assertEqual(self.op("critica")["tentativas"][0]["configuracaoEfetiva"]["situacao"], "nao-confirmada")
        self.erro("CONFIGURACAO_INVALIDA", self.resultado, self.despachar("depois"), configuracao={"modelo": "x"})

    def test_repetir_o_pedido_ou_o_autorrelato_nao_confirma(self):
        self.preparar()
        for tid, fonte, config_ in (
                ("ajuste", "perfil do despacho opencode", {"modelo": "haiku", "esforco": "high"}),
                ("critica", "relatado pelo subagente a partir do próprio contexto",
                 {"modelo": "claude-opus-5-5", "esforco": "low"})):
            r = self.resultado(self.despachar(tid), configuracao=dict(config_, fonte=fonte))
            self.assertEqual((r["aceito"], r["configuracaoEfetiva"]["situacao"]), (True, "nao-confirmada"), fonte)
            self.assertNotIn("modelo", r["configuracaoEfetiva"])

    def test_marcador_de_esforco_desconhecido_nao_vira_divergencia(self):
        self.preparar()
        r = self.resultado(self.despachar("ajuste"), configuracao={"modelo": "claude-haiku-5-5", "esforco": "2",
                                                                    "fonte": "init da sessão"})
        self.assertEqual((r["aceito"], r["configuracaoEfetiva"]["situacao"]), (True, "parcial"))
        self.assertNotIn("esforco", r["configuracaoEfetiva"])
        self.assertIn("desconsiderado: 2", r["configuracaoEfetiva"]["motivo"])

    def test_modelo_diferente_nao_e_aceito_sem_o_usuario(self):
        self.preparar()
        d = self.despachar("critica")
        outro = {"modelo": "claude-haiku-5-5", "esforco": "medium", "fonte": "init"}
        r = self.resultado(d, configuracao=outro)
        self.assertEqual((r["aceito"], r["status"], r["configuracaoEfetiva"]["situacao"]),
                         (False, "bloqueada", "divergente"))
        self.assertEqual(self.op("critica")["tentativas"][0]["resultado"], "recusada")
        mudancas.atualizar_tarefa(self.raiz, "limite-saque", "critica", "pendente", 1, por="teste")
        d = self.despachar("critica")
        r = self.resultado(d, configuracao=outro, aceitar_divergencia={"aprovadoPor": "Rafael",
                                                                       "confirmacao": "pode aceitar"})
        self.assertEqual((r["aceito"], r["status"]), (True, "concluida"))
        self.assertEqual(self.op("critica")["tentativas"][1]["divergenciaAceita"]["por"], "Rafael")

    def test_resultado_repetido_e_lease_errado(self):
        self.preparar()
        d = self.despachar("ajuste")
        self.erro("LEASE_INVALIDO", self.resultado, dict(d, lease="ls-outro"))
        self.resultado(d)
        r = self.resultado(d, "falhou", causa="teste")
        self.assertTrue(r["jaRegistrado"])
        self.assertEqual(self.op("ajuste")["status"], "concluida")

    def test_revisar_a_change_invalida_o_despacho(self):
        self.preparar()
        d = self.despachar("ajuste")
        novo = contrato(tarefas=[{"id": "ajuste", "titulo": "Outro ajuste", "escopo": ["src/log"]}])
        servico.revisar(self.raiz, self.p(id="limite-saque", contrato=novo, revisao=1))
        self.erro("LEASE_INVALIDO", self.resultado, d)

    def test_revisao_nova_descarta_despacho_de_tarefa_inalterada_e_libera_bloqueadas(self):
        self.preparar()
        d = self.despachar("ajuste")
        self.resultado(self.despachar("critica"), "bloqueada", causa="outro")
        novo = contrato(tarefas=servico.obter(self.raiz, {"id": "limite-saque"})["contrato"]["tarefas"])
        novo["deltas"][0]["conteudo"]["enunciado"] = "O sistema DEVE recusar e registrar o saque acima do limite."
        servico.revisar(self.raiz, self.p(id="limite-saque", contrato=novo, revisao=1))
        self.assertEqual((self.op("ajuste")["status"], self.op("critica")["status"]), ("pendente", "pendente"))
        self.assertNotIn("lease", self.op("ajuste"))
        self.assertEqual(self.op("ajuste")["tentativas"][-1]["resultado"], "descartada")
        self.erro("LEASE_INVALIDO", self.resultado, d)

    def test_resultado_com_evidencia(self):
        self.preparar()
        d = self.despachar("critica")
        self.resultado(d, evidencias=[{"cenario": f"{CAP}#limite-diario#acima-do-limite", "tipo": "teste",
                                       "resultado": "aprovado", "ambiente": "local", "comando": "go test",
                                       "fontes": [FONTE]}])
        ev = self.estado()["evidencias"][0]
        self.assertEqual((ev["tarefa"], self.op("critica")["tentativas"][0]["evidencias"]), ("critica", [ev["id"]]))


class ErgonomiaDeEvidenciaTest(OrquestracaoTeste):
    REF = f"{CAP}#limite-diario#acima-do-limite"

    def test_pacote_traz_o_modelo_e_manda_criar_arquivo_novo(self):
        self.preparar()
        p = self.despachar("critica")["pacote"]
        self.assertEqual(p["retorno"]["evidencias"][0]["cenario"], self.REF)
        self.assertIn("deve ser criado", p["arquivosNovos"])

    def test_todos_os_erros_de_evidencia_de_uma_vez_e_nada_gravado(self):
        self.preparar()
        d = self.despachar("critica")
        e = self.erro("EVIDENCIA_INVALIDA", self.resultado, d, evidencias=[
            {"cenario": self.REF, "tipo": "consulta"},
            {"cenario": "x#y#z", "tipo": "teste"},
            {"cenario": self.REF, "tipo": "teste", "resultado": "aprovado", "ambiente": "local", "comando": "x",
             "fontes": ["nao/existe.py"]}])
        self.assertEqual([x["caminho"] for x in e.erros],
                         ["evidencias[0].tipo", "evidencias[1].cenario", "evidencias[2].fontes[0]"])
        self.assertEqual(self.op("critica")["status"], "despachada")
        self.assertEqual(self.estado()["evidencias"], [])

    def test_caminho_simples_do_workspace_vale_como_fonte(self):
        self.preparar()
        caminho = "enginex-projects/enginex-wallet/internal/withdraw/service.go"
        for fonte in (caminho, caminho + ":4-8"):
            ev = mudancas.registrar_evidencia(self.raiz, "limite-saque", 1, {
                "cenario": self.REF, "tipo": "teste", "resultado": "aprovado", "ambiente": "local", "comando": "x",
                "fontes": [fonte]}, por="teste")["evidencia"]["fontes"][0]
            self.assertEqual((ev["tipo"], ev["repo"], ev["caminho"], bool(ev["hash"])),
                             ("codigo", "workspace", caminho, True))
        self.erro("EVIDENCIA_FONTE_INVALIDA", mudancas.registrar_evidencia, self.raiz, "limite-saque", 1, {
            "cenario": self.REF, "tipo": "teste", "resultado": "aprovado", "ambiente": "local", "comando": "x",
            "fontes": ["../../etc/passwd"]}, por="teste")


class OverrideTest(OrquestracaoTeste):
    def test_override_do_usuario_vale_na_proxima_delegacao(self):
        self.preparar()
        mudancas.reclassificar(self.raiz, "limite-saque", "ajuste", "alto", "quero revisão forte", 1, "Rafael",
                               "sobe para alto", por="orq")
        self.assertEqual(self.op("ajuste")["origemNivel"], "usuario")
        self.assertEqual(self.op("ajuste")["historicoNivel"][-1]["decididoPor"], "Rafael")
        self.assertEqual(self.estado()["aprovacao"]["revisao"], 1, "a aprovação é preservada")
        self.assertEqual(self.despachar("ajuste")["agente"], "kg-alto")
        self.erro("TAREFA_EM_EXECUCAO", mudancas.reclassificar, self.raiz, "limite-saque", "ajuste", "medio", "x", 1,
                  por="orq")

    def test_orquestrador_nao_desfaz_a_escolha_do_usuario(self):
        self.preparar()
        mudancas.reclassificar(self.raiz, "limite-saque", "ajuste", "alto", "x", 1, "Rafael", "ok", por="orq")
        self.erro("OVERRIDE_DO_USUARIO", mudancas.reclassificar, self.raiz, "limite-saque", "ajuste", "simples",
                  "economizar", 1, por="orq")
        self.erro("APROVACAO_NAO_HUMANA", mudancas.reclassificar, self.raiz, "limite-saque", "critica", "alto", "x", 1,
                  "orq", "ok", por="orq")


class EscalonamentoTest(OrquestracaoTeste):
    def falhar(self, causa="complexidade"):
        return self.resultado(self.despachar("ajuste"), "falhou", causa=causa)

    def test_desligado_por_padrao(self):
        self.preparar()
        r = self.falhar()
        self.assertEqual((r["status"], r["nivel"], r["escalonamento"]), ("bloqueada", "simples", None))

    def test_promove_por_complexidade_com_historico_e_limite(self):
        self.preparar()
        config.salvar("claude", None, escalonamento={"habilitado": True, "maxTentativas": 2, "maxPromocoes": 1})
        r = self.falhar()
        self.assertEqual((r["status"], r["nivel"], r["escalonamento"]["para"]), ("pendente", "medio", "medio"))
        self.assertEqual(self.op("ajuste")["historicoNivel"][-1]["origem"], "escalonamento")
        self.assertEqual(self.estado()["aprovacao"]["revisao"], 1)
        self.assertEqual(self.despachar("ajuste")["agente"], "kg-medio")
        r = orquestracao.resultado(self.raiz, "limite-saque", "ajuste", self.op("ajuste")["lease"]["token"], "falhou",
                                   "complexidade", por="orq")
        self.assertEqual((r["status"], r["nivel"]), ("bloqueada", "medio"))
        self.assertIn("limite", r["orientacao"])
        self.assertEqual(len(self.op("ajuste")["tentativas"]), 2)

    def test_configuracao_e_teste_nao_escalonam(self):
        self.preparar()
        config.salvar("claude", None, escalonamento={"habilitado": True})
        r = self.falhar("teste")
        self.assertEqual((r["status"], r["nivel"]), ("pendente", "simples"))
        r = self.falhar("teste")
        self.assertEqual((r["status"], r["nivel"]), ("bloqueada", "simples"), "limite de tentativas")
        mudancas.atualizar_tarefa(self.raiz, "limite-saque", "ajuste", "pendente", 1, por="teste")
        r = self.falhar("configuracao")
        self.assertEqual((r["status"], r["nivel"], r["escalonamento"]), ("bloqueada", "simples", None))
        self.erro("CAUSA_AUSENTE", orquestracao.resultado, self.raiz, "limite-saque", "ajuste", "x", "falhou")

    def test_nivel_escolhido_pelo_usuario_nao_e_trocado_sozinho(self):
        self.preparar()
        config.salvar("claude", None, escalonamento={"habilitado": True})
        mudancas.reclassificar(self.raiz, "limite-saque", "ajuste", "medio", "x", 1, "Rafael", "ok", por="orq")
        r = self.falhar()
        self.assertEqual((r["status"], r["nivel"]), ("bloqueada", "medio"))


class RetomadaTest(OrquestracaoTeste):
    def test_interrupcao_nao_repete_concluidas_e_exige_reconciliar(self):
        self.preparar()
        self.resultado(self.despachar("critica", sessao="s-antiga"))
        self.despachar("ajuste", sessao="s-antiga")
        r = orquestracao.retomar(self.raiz, "limite-saque", assumir=False, por="orq", sessao="s-nova")
        self.assertEqual((r["reconciliar"], [x["tarefa"] for x in r["emExecucao"]]), ([], ["ajuste"]))
        r = orquestracao.retomar(self.raiz, "limite-saque", assumir=True, por="orq", sessao="s-nova")
        self.assertEqual(([x["tarefa"] for x in r["reconciliar"]], r["concluidas"]), (["ajuste"], ["critica"]))
        self.assertIn("git status", r["reconciliar"][0]["conferir"])
        self.erro("TAREFA_DESPACHADA", self.despachar, "ajuste", sessao="s-nova")
        self.erro("TAREFA_NAO_DELEGAVEL", self.despachar, "critica", sessao="s-nova")
        self.assertNotIn("ajuste", [x["tarefa"] for x in self.plano()["prontas"]])
        self.erro("RECONCILIACAO_SEM_OBSERVACAO", orquestracao.reconciliar, self.raiz, "limite-saque", "ajuste",
                  "concluida", "", 1, por="orq")
        orquestracao.reconciliar(self.raiz, "limite-saque", "ajuste", "refazer", "nada foi escrito", 1, por="orq")
        self.assertEqual(self.op("ajuste")["tentativas"][0]["resultado"], "reconciliada-refazer")
        self.assertEqual(self.despachar("ajuste", sessao="s-nova")["agente"], "kg-simples")

    def test_lease_vencido(self):
        self.preparar()
        self.despachar("ajuste", minutos=1)
        with patch.dict("os.environ", {"KG_AGORA": "2026-01-01T02:00:00Z"}):
            self.assertTrue([x for x in self.plano()["bloqueadas"] if x["tarefa"] == "ajuste"][0]["reconciliar"])
            r = orquestracao.retomar(self.raiz, "limite-saque", por="orq")
            self.assertEqual(r["marcadas"], ["ajuste"])
            orquestracao.reconciliar(self.raiz, "limite-saque", "ajuste", "concluida", "diff completo e testes ok", 1,
                                     por="orq")
        self.assertEqual(self.op("ajuste")["status"], "concluida")


class TarefaVisualTest(OrquestracaoTeste):
    VISUAL = [{"id": "tela", "titulo": "Ajustar o layout da tela de saque", "escopo": ["web/saque.css"]}]

    def test_conclui_pelo_orquestrador_sem_ciclo_de_ui(self):
        self.preparar(self.VISUAL, {"tela": SIMPLES})
        d = self.despachar("tela")
        self.assertEqual(self.resultado(d)["status"], "concluida")
        self.assertNotIn("ui", self.op("tela"))

    def test_conclui_pelo_progresso_sem_ciclo_de_ui(self):
        self.preparar(self.VISUAL, {"tela": SIMPLES})
        mudancas.atualizar_tarefa(self.raiz, "limite-saque", "tela", "concluida", 1, por="teste")
        self.assertEqual(self.op("tela")["status"], "concluida")


if __name__ == "__main__":
    unittest.main()
