"""Specs e Changes (specs kg-specifications-changes e kg-dual-representation, parte de persistência)."""

import json
import subprocess
import sys
import threading
import unittest
from unittest.mock import patch

from normas_apoio import CAP, CLASSE, FONTE, REGRA, TOKEN_FALSO, NormasTeste, cenario, contrato, conteudo, delta_modificar
from kg_apoio import RAIZ_REAL

from kglib import ErroKG, arquivos
from kglib.normas import apresentacao, conformidade, modelo, mudancas, servico


class DominioTest(NormasTeste):
    def test_campos_obrigatorios_ausentes_apontam_os_caminhos_e_nada_e_publicado(self):
        e = self.erro("CONTRATO_INVALIDO", servico.criar, self.raiz, self.p(contrato={"id": "x", "titulo": "X"}))
        caminhos = {x["caminho"] for x in e.erros}
        self.assertTrue({"objetivo", "escopo", "deltas", "tarefas"} <= caminhos, caminhos)
        self.assertFalse((self.dados / "changes").exists())

    def test_toon_truncado_nao_publica(self):
        texto = modelo.serializar_contrato(modelo.normalizar_contrato(contrato()))
        for corte in (len(texto) // 4, len(texto) // 2, texto.index("tarefas[1]") + 12):
            with self.assertRaises(ErroKG) as ctx:
                servico.criar(self.raiz, self.p(contrato=texto[:corte]))
            self.assertTrue(ctx.exception.caminho, "a resposta indica onde está o problema")
        self.assertFalse((self.dados / "changes").exists())

    def test_requisito_exige_palavra_normativa_cenario_e_when_then(self):
        for ruim, codigo in ((conteudo("Recusa saques."), "ENUNCIADO_NAO_NORMATIVO"),
                             ({"enunciado": "O sistema DEVE x.", "cenarios": []}, "CENARIO_AUSENTE"),
                             (conteudo(cenarios=[{"id": "c", "nome": "C", "passos": ["algo acontece"]}]),
                              "CENARIO_INVALIDO")):
            c = contrato()
            c["deltas"][0]["conteudo"] = ruim
            self.erro(codigo, servico.criar, self.raiz, self.p(contrato=c))

    def test_tarefas_aciclicas_e_referencias_validas(self):
        ciclo = [{"id": "a", "titulo": "A", "depende": ["b"]}, {"id": "b", "titulo": "B", "depende": ["a"]}]
        self.erro("DEPENDENCIA_CICLICA", servico.criar, self.raiz, self.p(contrato=contrato(tarefas=ciclo)))
        self.erro("REFERENCIA_INVALIDA", servico.criar, self.raiz, self.p(contrato=contrato(
            tarefas=[{"id": "a", "titulo": "A", "depende": ["z"]}])))
        c = contrato()
        c["deltas"][0]["conteudo"]["nos"] = ["servico:nao-existe"]
        self.erro("REFERENCIA_INVALIDA", servico.criar, self.raiz, self.p(contrato=c))

    def test_caminhos_inseguros_sao_recusados(self):
        for cap in ("../x", "a/../../b", "/abs", "A", "a//b"):
            c = contrato()
            c["deltas"][0]["capacidade"] = cap
            self.erro("CAPACIDADE_INVALIDA", servico.criar, self.raiz, self.p(contrato=c))
        self.erro("CHANGE_ID_INVALIDO", servico.obter, self.raiz, {"id": "../../etc"})
        self.erro("CAMINHO_INVALIDO", servico.criar, self.raiz, self.p(contrato=contrato(
            tarefas=[{"id": "a", "titulo": "A", "escopo": ["../fora"]}])))

    def test_link_simbolico_nao_leva_escrita_para_fora(self):
        fora = self.tmp / "fora"
        fora.mkdir()
        (self.dados / "changes").symlink_to(fora, target_is_directory=True)
        with self.assertRaises(ErroKG):
            self.criar()
        self.assertEqual(list(fora.iterdir()), [])

    def test_segredo_e_autoria(self):
        c = contrato(design=f"senha: SuperSecreta123 token={TOKEN_FALSO}")
        with self.assertRaises(ErroKG) as ctx:
            servico.criar(self.raiz, self.p(contrato=c))
        self.assertNotIn("ghp_abcdefghij", str(ctx.exception))
        with patch.dict("os.environ", {"KG_AGENTE": ""}):
            self.erro("AUTORIA_AUSENTE", servico.criar, self.raiz, {"contrato": contrato()})


class BaselineEDeltasTest(NormasTeste):
    def test_proposta_nao_altera_a_baseline_e_a_change_mostra_a_diferenca(self):
        self.completar()
        antes = (self.dados / "specs" / "saque" / "limite.toon").read_bytes()
        self.criar(contrato("endurecer", deltas=[delta_modificar()]))
        mudancas.propor(self.raiz, "endurecer", 1, por="teste")
        self.assertEqual((self.dados / "specs" / "saque" / "limite.toon").read_bytes(), antes)
        self.assertIn("acima do limite diário", self.spec()["requisitos"][0]["enunciado"])
        textos = json.dumps(servico.visao(self.raiz, "endurecer")["canvas"], ensure_ascii=False)
        self.assertIn("recusar saques acima do limite diário", textos)
        self.assertIn("recusar e registrar o saque", textos)

    def test_depois_de_arquivar_o_antes_continua_sendo_o_anterior(self):
        def comparacao(cid):
            blocos = [b for s in servico.visao(self.raiz, cid)["canvas"]["secoes"] for b in s["blocos"]]
            return next(b for b in blocos if b["tipo"] == "comparacao")["colunas"]

        self.completar()
        self.assertIn("Não existe", comparacao("limite-saque")[0]["texto"])
        self.completar(contrato("endurecer", deltas=[delta_modificar()]))
        antes, depois = comparacao("endurecer")
        self.assertNotIn("registrar o saque", antes["texto"])
        self.assertIn("registrar o saque", depois["texto"])
        self.assertEqual(servico.conflitos(self.raiz, {"id": "endurecer"})["conflitos"], [])

    def test_projetos_independentes_com_o_mesmo_id(self):
        outro = self.tmp / "data" / "outro"
        outro.mkdir(parents=True)
        (outro / "schema.json").write_text((self.dados / "schema.json").read_text())
        self.completar()
        with patch.dict("os.environ", {"KG_PROJETO": "outro"}):
            self.assertEqual(servico.listar(self.raiz), [])
            self.assertEqual(servico.spec_listar(self.raiz)["specs"], [])
            c = contrato()
            c["deltas"][0]["conteudo"] = conteudo("O outro projeto DEVE fazer diferente.")
            servico.criar(self.raiz, self.p(contrato=c, classificacoes={"1.1": CLASSE}))
        self.assertEqual(servico.listar(self.raiz)[0]["estado"], "arquivada")
        self.assertIn("acima do limite", self.spec()["requisitos"][0]["enunciado"])
        self.assertTrue((outro / "changes" / "limite-saque" / "change.toon").is_file())

    def test_delta_sobre_requisito_inexistente_recusa_com_diagnostico(self):
        e = self.erro("REQUISITO_INEXISTENTE", servico.criar, self.raiz,
                      self.p(contrato=contrato(deltas=[delta_modificar("fantasma")])))
        self.assertEqual(e.caminho, "deltas[0].requisito")
        self.assertFalse((self.dados / "specs").exists())

    def test_renomear_preserva_identidade_historico_e_rastreio(self):
        self.completar()
        rastreio = json.loads((self.dados / "normativo" / "rastreabilidade.json").read_text())
        self.completar(contrato("renomear", deltas=[{"id": "d1", "capacidade": CAP, "operacao": "renomear",
                                                     "requisito": "limite-diario", "novoNome": "Teto diário"}]))
        r = servico.spec_obter(self.raiz, {"capacidade": CAP, "requisito": "limite-diario"})
        self.assertEqual((r["nome"], r["revisao"]), ("Teto diário", 2))
        self.assertEqual([h["change"] for h in r["historico"]], ["limite-saque", "renomear"])
        self.assertEqual(r["rastreio"]["fontes"], rastreio[f"{CAP}#limite-diario"]["fontes"])

    def test_remover_preserva_historico_e_identidade_nao_volta(self):
        self.completar()
        self.completar(contrato("remover", deltas=[{"id": "d1", "capacidade": CAP, "operacao": "remover",
                                                    "requisito": "limite-diario", "motivo": "limite saiu do produto"}]))
        s = self.spec()
        self.assertEqual(s["requisitos"], [])
        self.assertEqual(s["removidos"][0]["snapshot"]["nome"], "Limite diário")
        self.erro("ID_DUPLICADO", servico.criar, self.raiz, self.p(contrato=contrato("voltar")))

    def test_modificar_nao_pode_esquecer_cenario(self):
        self.completar()
        novo = delta_modificar(cenarios=[cenario("outro", "Outro")])
        self.erro("CENARIO_OMITIDO", servico.criar, self.raiz,
                  self.p(contrato=contrato("m", deltas=[novo])))
        novo["cenariosRemovidos"] = ["acima-do-limite"]
        self.criar(contrato("m", deltas=[novo]))

    def test_nome_e_dependencias_entre_requisitos(self):
        self.completar()
        dup = contrato("dup", deltas=[{"id": "d1", "capacidade": CAP, "operacao": "adicionar", "requisito": "outro",
                                       "nome": "limite DIARIO", "conteudo": conteudo()}])
        self.erro("NOME_DUPLICADO", servico.criar, self.raiz, self.p(contrato=dup))
        dep = contrato("dep", deltas=[{"id": "d1", "capacidade": CAP, "operacao": "adicionar", "requisito": "aviso",
                                       "nome": "Aviso", "conteudo": conteudo(depende=[f"{CAP}#limite-diario"])}])
        self.completar(dep)
        remover = contrato("rem", deltas=[{"id": "d1", "capacidade": CAP, "operacao": "remover",
                                           "requisito": "limite-diario", "motivo": "x"}])
        self.erro("DEPENDENCIA_REMOVIDA", servico.criar, self.raiz, self.p(contrato=remover))

    def test_change_pode_depender_do_requisito_de_outra_change(self):
        self.criar()
        filha = contrato("filha", deltas=[delta_modificar()], dependencias=["limite-saque"])
        self.criar(filha)
        self.iniciar("limite-saque")
        self.concluir("limite-saque")
        mudancas.propor(self.raiz, "filha", 1, por="teste")
        mudancas.aprovar(self.raiz, "filha", 1, "Rafael", "sim", por="teste")
        self.erro("DEPENDENCIA_PENDENTE", mudancas.iniciar, self.raiz, "filha", 1, por="teste")
        self.arquivar("limite-saque")
        mudancas.iniciar(self.raiz, "filha", 1, por="teste")


class CicloDeVidaTest(NormasTeste):
    def test_aprovacao_exige_pessoa_e_registra_quem_sessao_revisao_e_instante(self):
        self.criar()
        mudancas.propor(self.raiz, "limite-saque", 1, por="teste")
        for nome in ("teste", "claude", "Codex", "kg-orquestrador", "gpt-6"):
            self.erro("APROVACAO_NAO_HUMANA", mudancas.aprovar, self.raiz, "limite-saque", 1, nome, "ok", por="teste")
        self.erro("APROVACAO_HUMANA_AUSENTE", mudancas.aprovar, self.raiz, "limite-saque", 1, "", "ok", por="teste")
        self.erro("APROVACAO_SEM_CONFIRMACAO", mudancas.aprovar, self.raiz, "limite-saque", 1, "Rafael", "",
                  por="teste")
        mudancas.aprovar(self.raiz, "limite-saque", 1, "Rafael", "aprovado", por="claude", sessao="s-abc")
        a = self.estado()["aprovacao"]
        self.assertEqual((a["aprovadoPor"], a["registradoPor"], a["sessao"], a["revisao"], a["em"]),
                         ("Rafael", "claude", "s-abc", 1, "2026-01-01T00:00:00Z"))

    def test_transicoes_invalidas(self):
        self.criar()
        self.erro("TRANSICAO_INVALIDA", mudancas.aprovar, self.raiz, "limite-saque", 1, "Rafael", "ok", por="teste")
        self.erro("TRANSICAO_INVALIDA", mudancas.iniciar, self.raiz, "limite-saque", 1, por="teste")
        self.erro("TRANSICAO_INVALIDA", mudancas.arquivar, self.raiz, "limite-saque", 1, por="teste")
        self.erro("TRANSICAO_INVALIDA", mudancas.atualizar_tarefa, self.raiz, "limite-saque", "1.1", "concluida", 1,
                  por="teste")

    def test_propor_exige_classificacao(self):
        self.criar(classes={})
        e = self.erro("TAREFA_SEM_CLASSIFICACAO", mudancas.propor, self.raiz, "limite-saque", 1, por="teste")
        self.assertIn("1.1", e.mensagem)

    def test_progresso_nao_muda_a_revisao_nem_invalida_a_aprovacao(self):
        self.criar()
        self.iniciar()
        antes = self.estado()
        mudancas.atualizar_tarefa(self.raiz, "limite-saque", "1.1", "concluida", 1, por="teste")
        depois = self.estado()
        self.assertEqual((depois["revisao"], depois["hash"], depois["aprovacao"]),
                         (antes["revisao"], antes["hash"], antes["aprovacao"]))

    def test_alterar_requisito_aprovado_invalida_aprovacao_e_verificacao(self):
        self.criar()
        self.iniciar()
        self.concluir()
        mudancas.verificar(self.raiz, "limite-saque", 1, por="teste")
        novo = contrato()
        novo["deltas"][0]["conteudo"] = conteudo("O sistema DEVE recusar saques acima de dois mil.")
        r = servico.revisar(self.raiz, self.p(id="limite-saque", contrato=novo, revisao=1))
        e = self.estado()
        self.assertEqual((r["revisao"], r["apresentacao"], e["estado"]), (2, "desatualizada", "rascunho"))
        self.assertIsNone(e["aprovacao"])
        self.assertIsNone(e["verificacao"])
        self.erro("TRANSICAO_INVALIDA", mudancas.arquivar, self.raiz, "limite-saque", 2, por="teste")
        self.erro("TRANSICAO_INVALIDA", mudancas.iniciar, self.raiz, "limite-saque", 2, por="teste")
        self.erro("APRESENTACAO_DESATUALIZADA", mudancas.propor, self.raiz, "limite-saque", 2, por="teste")

    def test_arquivo_prematuro_e_recusado(self):
        self.criar(contrato(tarefas=[{"id": "1.1", "titulo": "A"}, {"id": "1.2", "titulo": "B"}]))
        self.iniciar()
        mudancas.atualizar_tarefa(self.raiz, "limite-saque", "1.1", "concluida", 1, por="teste")
        self.evidencia()
        e = self.erro("VERIFICACAO_REPROVADA", mudancas.verificar, self.raiz, "limite-saque", 1, por="teste")
        self.assertEqual(e.extra["matriz"]["tarefasPendentes"], ["1.2"])
        self.erro("TRANSICAO_INVALIDA", mudancas.arquivar, self.raiz, "limite-saque", 1, por="teste")

    def test_tarefa_opcional_nao_bloqueia_e_dependencia_ordena(self):
        self.criar(contrato(tarefas=[{"id": "a", "titulo": "A"}, {"id": "b", "titulo": "B", "depende": ["a"]},
                                     {"id": "o", "titulo": "Opcional", "obrigatoria": False}]))
        self.iniciar()
        self.erro("DEPENDENCIA_PENDENTE", mudancas.atualizar_tarefa, self.raiz, "limite-saque", "b", "concluida", 1,
                  por="teste")
        for t in ("a", "b"):
            mudancas.atualizar_tarefa(self.raiz, "limite-saque", t, "concluida", 1, por="teste")
        self.evidencia()
        self.arquivar()

    def test_arquivo_idempotente(self):
        self.completar()
        bytes_ = (self.dados / "specs" / "saque" / "limite.toon").read_bytes()
        r = mudancas.arquivar(self.raiz, "limite-saque", 1, por="teste")
        self.assertTrue(r["jaArquivada"])
        self.assertEqual((self.dados / "specs" / "saque" / "limite.toon").read_bytes(), bytes_)
        self.assertEqual(self.spec()["revisao"], 1)

    def test_cancelamento_preserva_historico(self):
        self.criar()
        mudancas.cancelar(self.raiz, "limite-saque", "mudou a prioridade", por="teste")
        e = self.estado()
        self.assertEqual(e["estado"], "cancelada")
        self.assertEqual([h["operacao"] for h in e["historico"]], ["criar", "cancelar"])
        self.assertTrue((self.dados / "changes" / "limite-saque" / "change.toon").is_file())
        self.erro("TRANSICAO_INVALIDA", servico.revisar, self.raiz,
                  self.p(id="limite-saque", contrato=contrato(), revisao=1))


class ConcorrenciaTest(NormasTeste):
    def test_escritas_concorrentes_da_mesma_base(self):
        self.criar()
        a, b = contrato(), contrato()
        a["objetivo"], b["objetivo"] = "Objetivo A", "Objetivo B"
        servico.revisar(self.raiz, self.p(id="limite-saque", contrato=a, revisao=1))
        e = self.erro("REVISAO_CONFLITANTE", servico.revisar, self.raiz,
                      self.p(id="limite-saque", contrato=b, revisao=1))
        self.assertEqual(e.extra["revisaoAtual"], 2)
        self.assertEqual(e.extra["diff"][0]["secao"], "objetivo")

    def test_threads_concorrentes_so_uma_vence(self):
        self.criar()
        resultados = []

        def revisar(i):
            c = contrato()
            c["objetivo"] = f"Objetivo {i}"
            try:
                servico.revisar(self.raiz, self.p(id="limite-saque", contrato=c, revisao=1))
                resultados.append("ok")
            except ErroKG as erro:
                resultados.append(erro.codigo)

        threads = [threading.Thread(target=revisar, args=(i,)) for i in range(6)]
        for t in threads:
            t.start()
        for t in threads:
            t.join()
        self.assertEqual(sorted(resultados), ["REVISAO_CONFLITANTE"] * 5 + ["ok"])
        self.assertEqual(self.revisao(), 2)

    def preparar_concorrentes(self):
        self.completar()
        a = contrato("a", deltas=[delta_modificar(texto="O sistema DEVE fazer A.")])
        b = contrato("b", deltas=[delta_modificar(texto="O sistema DEVE fazer B.")])
        self.criar(a)
        self.criar(b)

    def test_duas_changes_no_mesmo_requisito_a_segunda_exige_rebase(self):
        self.preparar_concorrentes()
        mudancas.propor(self.raiz, "a", 1, por="teste")
        mudancas.propor(self.raiz, "b", 1, por="teste")
        e = self.erro("CONFLITO_BLOQUEANTE", mudancas.aprovar, self.raiz, "a", 1, "Rafael", "ok", por="teste")
        cid = e.erros[0]["id"]
        mudancas.resolver_conflito(self.raiz, "a", cid, "a", "A é urgente", por="teste")
        self.iniciar("a")
        self.erro("CONFLITO_BLOQUEANTE", mudancas.aprovar, self.raiz, "b", 1, "Rafael", "ok", por="teste")
        self.concluir("a")
        self.arquivar("a")
        self.erro("BASELINE_DIVERGENTE", mudancas.aprovar, self.raiz, "b", 1, "Rafael", "ok", por="teste")
        divergente = servico.conflitos(self.raiz, {"id": "b"})["conflitos"][0]
        self.assertEqual((divergente["tipo"], divergente["bloqueia"]), ("baseline-divergente", True))
        self.erro("CONFLITO_EXIGE_REBASE", mudancas.resolver_conflito, self.raiz, "b", divergente["id"], "b", "x",
                  por="teste")
        self.erro("REBASE_SEM_RESOLUCAO", mudancas.rebase, self.raiz, "b", 1, {}, por="teste")
        r = mudancas.rebase(self.raiz, "b", 1, {"d1": {"acao": "manter", "justificativa": "B sobrepõe A"}},
                            por="teste")
        self.assertEqual((r["revisao"], r["apresentacao"]), (2, "atual"))
        self.completar_existente("b")
        self.assertIn("fazer B", self.spec()["requisitos"][0]["enunciado"])
        self.assertEqual(self.spec()["requisitos"][0]["revisao"], 3)

    def completar_existente(self, cid):
        self.iniciar(cid)
        self.concluir(cid)
        self.arquivar(cid)

    def test_arquivar_revalida_a_baseline_mesmo_verificada(self):
        self.preparar_concorrentes()
        for cid in ("a", "b"):
            mudancas.propor(self.raiz, cid, 1, por="teste")
        # B fica verificada antes de A existir como proposta concorrente: simulamos pela resolução a favor de B e depois A
        conflitos = servico.conflitos(self.raiz, {"id": "b"})["conflitos"]
        mudancas.resolver_conflito(self.raiz, "b", conflitos[0]["id"], "b", "B primeiro", por="teste")
        self.completar_existente("b")
        self.erro("BASELINE_DIVERGENTE", mudancas.aprovar, self.raiz, "a", 1, "Rafael", "ok", por="teste")

    def test_mudancas_disjuntas_coexistem(self):
        self.criar(contrato("a"))
        self.criar(contrato("b", deltas=[{"id": "d1", "capacidade": CAP, "operacao": "adicionar", "requisito": "aviso",
                                          "nome": "Aviso", "conteudo": conteudo(cenarios=[cenario("c2", "C2")])}],
                            tarefas=[{"id": "1.1", "titulo": "Avisar", "escopo": ["docs/aviso.md"]}]))
        for cid in ("a", "b"):
            self.iniciar(cid)
            self.concluir(cid)
        self.arquivar("a")
        self.arquivar("b")
        self.assertEqual([r["id"] for r in self.spec()["requisitos"]], ["aviso", "limite-diario"])


class Interrupcao(BaseException):
    pass


class TransacaoTest(NormasTeste):
    def preparar(self):
        self.criar()
        self.iniciar()
        self.concluir()
        mudancas.verificar(self.raiz, "limite-saque", 1, por="teste")

    def falhar_em(self, nome, indice=0):
        def ponto(n, i=0):
            if n == nome and i == indice:
                raise Interrupcao()
        return patch.object(arquivos, "ponto", ponto)

    def versao(self):
        with arquivos.leitura(self.dados):
            pass
        spec = (self.dados / "specs" / "saque" / "limite.toon").is_file()
        rastreio = (self.dados / "normativo" / "rastreabilidade.json").is_file()
        return spec, rastreio, self.estado()["estado"]

    def test_interrupcao_antes_do_commit_expoe_a_versao_antiga(self):
        self.preparar()
        with self.falhar_em("apos-preparo"), self.assertRaises(Interrupcao):
            mudancas.arquivar(self.raiz, "limite-saque", 1, por="teste")
        self.assertEqual(self.versao(), (False, False, "verificada"))
        self.assertFalse((self.dados / ".transacao").exists())
        mudancas.arquivar(self.raiz, "limite-saque", 1, por="teste")

    def test_interrupcao_em_cada_ponto_depois_do_commit_expoe_a_versao_nova_integral(self):
        self.preparar()
        copia = self.tmp / "copia"
        import shutil
        shutil.copytree(self.dados, copia)
        for indice in range(7):
            shutil.rmtree(self.dados)
            shutil.copytree(copia, self.dados)
            with self.subTest(indice=indice):
                try:
                    with self.falhar_em("durante-aplicacao", indice):
                        mudancas.arquivar(self.raiz, "limite-saque", 1, por="teste")
                except Interrupcao:
                    pass
                self.assertEqual(self.versao(), (True, True, "arquivada"))
                self.assertTrue(mudancas.arquivar(self.raiz, "limite-saque", 1, por="teste")["jaArquivada"])
                self.assertEqual(self.spec()["revisao"], 1)

    def test_processo_morto_no_meio_e_recuperado_pela_proxima_leitura(self):
        self.preparar()
        script = f"""
import os, sys
sys.path.insert(0, {str(RAIZ_REAL / 'scripts')!r})
from pathlib import Path
from kglib import arquivos
from kglib.normas import mudancas
def ponto(n, i=0):
    if n == "durante-aplicacao" and i == 2:
        os._exit(9)
arquivos.ponto = ponto
mudancas.arquivar(Path({str(self.raiz)!r}), "limite-saque", 1, por="teste")
"""
        r = subprocess.run([sys.executable, "-c", script], env=dict(self.env), capture_output=True, text=True)
        self.assertEqual(r.returncode, 9, r.stderr)
        self.assertTrue((self.dados / ".transacao" / "commit.json").is_file())
        self.assertEqual(servico.listar(self.raiz)[0]["estado"], "arquivada")
        self.assertEqual(self.spec()["revisao"], 1)
        self.assertFalse((self.dados / ".transacao").exists())

    def test_erro_de_disco_antes_do_commit_nao_deixa_residuo(self):
        self.preparar()
        with patch.object(arquivos.os, "replace", side_effect=OSError("disco cheio")), self.assertRaises(OSError):
            mudancas.arquivar(self.raiz, "limite-saque", 1, por="teste")
        self.assertEqual(self.versao(), (False, False, "verificada"))


class CliEMcpTest(NormasTeste):
    def test_fluxo_pela_cli_usa_as_mesmas_regras(self):
        origem = self.tmp / "change.json"
        origem.write_text(json.dumps(contrato()))
        classes = self.tmp / "classes.json"
        classes.write_text(json.dumps({"1.1": CLASSE}))
        r = self.kg_json("change", "criar", "--de", str(origem), "--classificacoes", str(classes))
        self.assertEqual(r["estado"], "rascunho")
        self.kg("change", "validar", "limite-saque")
        self.kg("change", "propor", "limite-saque", "--revisao", "1")
        r = self.kg("change", "aprovar", "limite-saque", "--revisao", "1", "--aprovado-por", "teste",
                    "--confirmacao", "ok", "--json", esperar=1)
        self.assertEqual(json.loads(r.stderr)["codigo"], "APROVACAO_NAO_HUMANA")
        self.kg("change", "aprovar", "limite-saque", "--revisao", "1", "--aprovado-por", "Rafael",
                "--confirmacao", "aprovo")
        self.kg("change", "iniciar", "limite-saque", "--revisao", "1")
        self.kg("change", "tarefa", "limite-saque", "1.1", "concluida", "--revisao", "1")
        ref = f"{CAP}#limite-diario#acima-do-limite"
        base = ["change", "evidencia", "limite-saque", "--revisao", "1", "--cenario", ref, "--ambiente", "local",
                "--fonte", FONTE]
        self.kg(*base, "--executar", "--", sys.executable, "-c", "raise SystemExit(3)", esperar=1)
        self.kg("change", "verificar", "limite-saque", "--revisao", "1", esperar=1)
        r = json.loads(self.kg(*base, "--json", "--executar", "--", sys.executable, "-c",
                               "raise SystemExit(3 and 0)").stdout)
        self.assertEqual((r["evidencia"]["resultado"], r["evidencia"]["origem"]), ("aprovado", "executado"))
        m = self.kg_json("change", "conformidade", "limite-saque")
        # o comando que falhava continua registrado como falho até ser reexecutado
        self.assertEqual(m["cenarios"][0]["estado"], "falhou")
        r = json.loads(self.kg(*base, "--json", "--executar", "--", sys.executable, "-c", "raise SystemExit(3)",
                               esperar=1).stdout)
        self.assertEqual(r["evidencia"]["codigoSaida"], 3)

    def test_ferramentas_mcp_e_referencias_ao_grafo(self):
        from kglib import mcp

        c = contrato()
        c["deltas"][0]["conteudo"]["nos"] = [REGRA]

        def chamar(nome, args):
            r = mcp.chamar_ferramenta(nome, args)
            return r["isError"], r["structuredContent"]

        falhou, r = chamar("kg_change_criar", {"contrato": c, "classificacoes": {"1.1": CLASSE}})
        self.assertFalse(falhou, r)
        _, r = chamar("kg_change_obter", {"id": "limite-saque", "itens": ["delta:d1", "tarefa:1.1"]})
        self.assertEqual(set(r["itens"]), {"delta:d1", "tarefa:1.1"})
        _, r = chamar("kg_change_obter", {"id": "limite-saque", "formato": "toon"})
        self.assertTrue(r["toon"].startswith("esquema: 1\nid: limite-saque\n"))
        _, r = chamar("kg_change_obter", {"id": "limite-saque", "secao": ["objetivo", "progresso"]})
        self.assertEqual(r["progresso"]["1.1"]["nivel"], "simples")
        self.assertEqual(r["progresso"]["1.1"]["status"], "pendente")
        self.assertNotIn("deltas", r)
        falhou, r = chamar("kg_change_aprovar", {"id": "limite-saque", "revisao": 1, "aprovadoPor": "claude",
                                                 "confirmacao": "ok"})
        self.assertTrue(falhou)
        self.completar_via_servico()
        _, no = chamar("kg_mostrar", {"id": REGRA})
        self.assertEqual(no["especificacoes"][0]["requisito"], f"{CAP}#limite-diario")
        nomes = {f[0] for f in mcp.FERRAMENTAS}
        self.assertTrue({"kg_buscar", "kg_registrar", "canvas_criar", "kg_change_arquivar"} <= nomes)

    def completar_via_servico(self):
        self.iniciar()
        self.concluir()
        self.arquivar()

    def test_canvas_comum_recusa_bloco_norma(self):
        from kglib import armazenamento, canvas

        schema = armazenamento.carregar_schema(self.raiz)
        for doc in ({"titulo": "x", "blocos": [{"id": "a", "tipo": "norma", "visao": "escopo", "itens": []}]},
                    {"titulo": "x", "mudanca": {"id": "a", "revisao": 1, "hash": "h"},
                     "blocos": [{"id": "a", "tipo": "markdown", "texto": "t"}]}):
            with self.assertRaises(ErroKG):
                canvas.criar(self.raiz, schema, doc, por="teste")


class ApresentacaoTest(NormasTeste):
    def test_canvas_gerado_cobre_tudo_e_e_renderizavel(self):
        self.criar()
        doc = servico.canvas(self.raiz, {"id": "limite-saque"})["canvas"]
        refs = {r for _, b in apresentacao.blocos_norma(doc) for r in b["itens"]}
        esperado = modelo.itens_normativos(modelo.normalizar_contrato(contrato()))
        self.assertTrue(set(esperado) <= refs)
        self.assertEqual(doc["mudanca"], {"id": "limite-saque", "revisao": 1, "hash": self.estado()["hash"]})
        resolvido = servico.canvas(self.raiz, {"id": "limite-saque", "resolvido": True})["canvas"]
        self.assertNotIn('"norma"', json.dumps(resolvido))
        from kglib import canvas_markdown
        md = canvas_markdown.exportar(dict(resolvido, id="limite-saque", revisao=1))
        self.assertIn("Acima do limite", md)

    def test_cenario_omitido_e_apontado_e_o_canvas_valido_anterior_fica(self):
        self.criar()
        antes = (self.dados / "changes" / "limite-saque" / "canvas.json").read_bytes()
        doc = servico.canvas(self.raiz, {"id": "limite-saque"})["canvas"]
        ref = f"cenario:{CAP}#limite-diario#acima-do-limite"
        for _, bloco in apresentacao.blocos_norma(doc):
            bloco["itens"] = [i for i in bloco["itens"] if i != ref]
        h = self.estado()["hash"]
        atual = servico.canvas(self.raiz, {"id": "limite-saque"})["canvasHash"]
        e = self.erro("COBERTURA_INCOMPLETA", servico.publicar_canvas, self.raiz,
                      self.p(id="limite-saque", revisao=1, canvas=doc, canvasBase=atual))
        self.assertEqual(e.erros[0]["itens"], [ref])
        self.assertEqual((self.dados / "changes" / "limite-saque" / "canvas.json").read_bytes(), antes)
        self.assertEqual(self.estado()["hash"], h)

    def test_referencia_inventada_e_recusada(self):
        self.criar()
        doc = servico.canvas(self.raiz, {"id": "limite-saque"})["canvas"]
        doc["secoes"].append({"id": "x", "titulo": "X", "blocos": [
            {"id": "z", "tipo": "norma", "visao": "requisitos", "itens": ["requisito:inventado#novo"]}]})
        atual = servico.canvas(self.raiz, {"id": "limite-saque"})["canvasHash"]
        self.erro("REFERENCIA_NORMATIVA_INVALIDA", servico.publicar_canvas, self.raiz,
                  self.p(id="limite-saque", revisao=1, canvas=doc, canvasBase=atual))

    def test_toon_mudou_canvas_antigo_bloqueia_aprovacao_ate_regenerar(self):
        self.criar()
        novo = contrato()
        novo["objetivo"] = "Outro objetivo."
        servico.revisar(self.raiz, self.p(id="limite-saque", contrato=novo, revisao=1))
        self.assertEqual(servico.listar(self.raiz)[0]["apresentacao"], "desatualizada")
        v = servico.visao(self.raiz, "limite-saque")
        self.assertIn("desatualizado", v["aviso"])
        self.erro("APRESENTACAO_DESATUALIZADA", mudancas.propor, self.raiz, "limite-saque", 2, por="teste")
        servico.publicar_canvas(self.raiz, self.p(id="limite-saque", revisao=2))
        self.aprovar()

    def test_narrativa_se_conserva_e_regenerar_nao_muda_a_semantica(self):
        self.criar()
        self.aprovar()
        antes = self.estado()
        servico.publicar_canvas(self.raiz, self.p(id="limite-saque", revisao=1, narrativa=[
            {"id": "n1", "tipo": "markdown", "texto": "Explicação para quem aprova."}]))
        depois = self.estado()
        self.assertEqual((depois["revisao"], depois["hash"], depois["aprovacao"]),
                         (antes["revisao"], antes["hash"], antes["aprovacao"]))
        doc = servico.canvas(self.raiz, {"id": "limite-saque"})["canvas"]
        self.assertIn("narrativa", [s["id"] for s in doc["secoes"]])
        r = servico.publicar_canvas(self.raiz, self.p(id="limite-saque", revisao=1, narrativa=[
            {"id": "n2", "tipo": "markdown", "texto": "O sistema DEVE fazer algo novo."}]))
        self.assertIn("não cria obrigação", r["avisos"][0]["mensagem"])

    def test_substituir_apresentacao_atual_exige_a_base(self):
        self.criar()
        doc = servico.canvas(self.raiz, {"id": "limite-saque"})["canvas"]
        doc["titulo"] = "Outro título"
        e = self.erro("APRESENTACAO_CONFLITANTE", servico.publicar_canvas, self.raiz,
                      self.p(id="limite-saque", revisao=1, canvas=doc))
        servico.publicar_canvas(self.raiz, self.p(id="limite-saque", revisao=1, canvas=doc,
                                                  canvasBase=e.extra["canvasHash"]))
        self.erro("APRESENTACAO_CONFLITANTE", servico.publicar_canvas, self.raiz,
                  self.p(id="limite-saque", revisao=1, canvas=doc, canvasBase=e.extra["canvasHash"]))

    def test_historico_por_revisao_e_visao_navega_na_mesma_revisao(self):
        self.criar()
        novo = contrato()
        novo["objetivo"] = "Objetivo da revisão dois."
        servico.revisar(self.raiz, self.p(id="limite-saque", contrato=novo, revisao=1))
        servico.publicar_canvas(self.raiz, self.p(id="limite-saque", revisao=2))
        v1 = json.dumps(servico.visao(self.raiz, "limite-saque", 1), ensure_ascii=False)
        self.assertIn("Recusar saques acima do limite diário.", v1)
        self.assertNotIn("Objetivo da revisão dois.", v1)
        self.assertIn("Objetivo da revisão dois.",
                      json.dumps(servico.visao(self.raiz, "limite-saque"), ensure_ascii=False))
        d = servico.diff(self.raiz, {"id": "limite-saque"})
        self.assertEqual([m["secao"] for m in d["mudancas"]], ["objetivo"])


class EvidenciaSuperadaTest(NormasTeste):
    """Prova com fonte envelhecida deixa de contar quando há prova válida da mesma revisão registrada depois."""

    REF = f"{CAP}#limite-diario#acima-do-limite"

    def situacao(self, *evidencias):
        if not (self.dados / "changes" / "limite-saque").is_dir():
            self.criar()
        contrato_ = servico.obter(self.raiz, {"id": "limite-saque"})["contrato"]
        estado = dict(self.estado())
        estado["evidencias"] = [{"id": eid, "cenario": self.REF, "tipo": "teste", "resultado": resultado,
                                 "revisao": estado["revisao"], "hash": estado["hash"], "em": em, "ambiente": "local",
                                 "comando": comando} for eid, comando, resultado, em, _ in evidencias]
        velhas = {eid for eid, *_, envelheceu in evidencias if envelheceu}
        with patch.object(conformidade, "_fontes_mudaram",
                          lambda raiz, e: "fonte removida: workspace:a.rs" if e["id"] in velhas else None):
            return conformidade.matriz(self.raiz, contrato_, estado)["cenarios"][0]

    def test_envelhecida_com_prova_valida_mais_nova_aprova(self):
        linha = self.situacao(("ev-velha", "cargo test antigo", "aprovado", "2026-01-01T00:00:00Z", True),
                              ("ev-nova", "cargo test novo", "aprovado", "2026-01-02T00:00:00Z", False))
        self.assertEqual(linha["estado"], "aprovado")
        self.assertNotIn("motivo", linha)
        marcas = {e["id"]: e.get("superada", False) for e in linha["evidencias"]}
        self.assertEqual(marcas, {"ev-velha": True, "ev-nova": False})

    def test_envelhecida_com_prova_valida_mais_antiga_continua_desatualizada(self):
        linha = self.situacao(("ev-valida", "cargo test outro", "aprovado", "2026-01-01T00:00:00Z", False),
                              ("ev-velha", "cargo test antigo", "aprovado", "2026-01-02T00:00:00Z", True))
        self.assertEqual((linha["estado"], linha["motivo"]), ("desatualizado", "fonte removida: workspace:a.rs"))
        self.assertFalse(any(e.get("superada") for e in linha["evidencias"]))

    def test_so_envelhecida_fica_desatualizada(self):
        linha = self.situacao(("ev-velha", "cargo test antigo", "aprovado", "2026-01-01T00:00:00Z", True))
        self.assertEqual(linha["estado"], "desatualizado")
        self.assertEqual(len(linha["evidencias"]), 1)

    def test_falha_valida_prevalece(self):
        linha = self.situacao(("ev-velha", "cargo test antigo", "aprovado", "2026-01-01T00:00:00Z", True),
                              ("ev-falha", "cargo test novo", "falhou", "2026-01-02T00:00:00Z", False))
        self.assertEqual(linha["estado"], "falhou")
        linha = self.situacao(("ev-falha", "cargo test x", "falhou", "2026-01-01T00:00:00Z", False),
                              ("ev-velha", "cargo test antigo", "aprovado", "2026-01-02T00:00:00Z", True))
        self.assertEqual(linha["estado"], "falhou")


class FaseTest(NormasTeste):
    """Change roadmap-por-fase, requisito changes#fase-da-change."""

    def test_c1_fase_em_change_aprovada_nao_cria_revisao_nem_invalida_aprovacao(self):
        self.criar()
        self.aprovar()
        antes = self.estado()
        r = servico.fase(self.raiz, self.p(id="limite-saque", fase={"id": "F2", "nome": "Operação universal"}))
        depois = self.estado()
        self.assertTrue(r["mudou"])
        self.assertEqual(depois["fase"], {"id": "F2", "nome": "Operação universal"})
        self.assertEqual((depois["revisao"], depois["hash"], depois["estado"]),
                         (antes["revisao"], antes["hash"], "aprovada"))
        self.assertEqual(depois["aprovacao"], antes["aprovacao"])
        self.assertEqual(depois["historico"][-1]["operacao"], "fase")
        self.assertEqual(depois["historico"][-1]["fase"], "F2")
        mudancas.iniciar(self.raiz, "limite-saque", depois["revisao"], por="teste")  # aprovação segue válida
        self.assertFalse(servico.fase(self.raiz, self.p(id="limite-saque", fase={"id": "F2", "nome":
                                                                                 "Operação universal"}))["mudou"])
        self.assertEqual(servico.obter(self.raiz, {"id": "limite-saque"})["fase"]["id"], "F2")
        self.assertEqual(servico.listar(self.raiz)[0]["fase"]["id"], "F2")

    def test_c2_fase_invalida_e_recusada_com_caminho_e_dica(self):
        self.criar()
        for ruim, caminho in (({"id": "fase dois"}, "fase.id"), ({"id": "F2", "nome": "a\nb"}, "fase.nome"),
                              ({"id": "F2", "extra": 1}, "fase")):
            e = self.erro("FASE_INVALIDA", servico.fase, self.raiz, self.p(id="limite-saque", fase=ruim))
            self.assertEqual(e.caminho, caminho)
            self.assertTrue(e.dica)
        self.assertNotIn("fase", self.estado())

    def test_c3_fase_em_change_arquivada(self):
        self.completar()
        servico.fase(self.raiz, self.p(id="limite-saque", fase={"id": "F0"}))
        e = self.estado()
        self.assertEqual((e["estado"], e["fase"]), ("arquivada", {"id": "F0"}))
        servico.fase(self.raiz, self.p(id="limite-saque", fase=None))
        self.assertNotIn("fase", self.estado())

    def test_fase_no_contrato_vai_para_o_estado_fora_do_hash(self):
        r = self.criar(contrato(fase={"id": "F1"}))
        sem = modelo.hash_contrato(modelo.normalizar_contrato(contrato()))
        self.assertEqual(r["hash"], sem)
        self.assertEqual(self.estado()["fase"], {"id": "F1"})
        self.assertNotIn("fase", (self.dados / "changes" / "limite-saque" / "change.toon").read_text())
        r = servico.revisar(self.raiz, self.p(id="limite-saque", revisao=1, contrato=contrato(fase="F3")))
        self.assertEqual((r["revisao"], self.estado()["fase"]), (1, {"id": "F3"}))


if __name__ == "__main__":
    unittest.main()
