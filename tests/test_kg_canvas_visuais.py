import copy
import json
import sys
import unittest

from kg_apoio import RAIZ_REAL, sem_editoriais

sys.path.insert(0, str(RAIZ_REAL / "scripts"))
from kglib import canvas_dsl  # noqa: E402
from kglib.canvas_dsl import ErroDSL  # noqa: E402

BASE = json.loads((RAIZ_REAL / "tests" / "fixtures" / "canvas" / "visuais.json").read_text(encoding="utf-8"))


def bloco(doc, bid):
    for s in doc["secoes"]:
        for b in s["blocos"]:
            if b["id"] == bid:
                return b
    raise KeyError(bid)


class VisuaisTest(unittest.TestCase):
    def falha(self, mutar, codigo=None):
        doc = copy.deepcopy(BASE)
        mutar(doc)
        with self.assertRaises(ErroDSL) as ctx:
            canvas_dsl.validar_documento(doc)
        if codigo:
            self.assertEqual(ctx.exception.codigo, codigo, ctx.exception)
        return ctx.exception

    def test_fixture_valida_com_os_12_padroes(self):
        self.assertEqual(sem_editoriais(canvas_dsl.validar_documento(copy.deepcopy(BASE))), [])
        padroes = {b["padrao"] for s in BASE["secoes"] for b in s["blocos"] if b["tipo"] == "visual"}
        self.assertEqual(len(padroes), 12)

    def test_envelope(self):
        e = self.falha(lambda d: bloco(d, "v-anatomia").update(padrao="calendario"))
        self.assertIn("anatomia", e.dica)
        e = self.falha(lambda d: bloco(d, "v-anatomia").update(cor="red"))
        self.assertEqual(e.caminho, "secoes[0].blocos[0].cor")

    def test_um_invalido_por_padrao(self):
        casos = {
            "v-anatomia": (lambda b: b["dados"]["partes"][1].update(pai="x"), "DSL_REFERENCIA_INVALIDA"),
            "v-explodida": (lambda b: b["dados"]["camadas"].__delitem__(slice(1, None)), "DSL_ESQUEMA_INVALIDO"),
            "v-estados": (lambda b: b["dados"]["estados"][1].update(inicial=True), "DSL_ESQUEMA_INVALIDO"),
            "v-sequencia": (lambda b: b["dados"]["mensagens"][0].update(para="ninguem"), "DSL_REFERENCIA_INVALIDA"),
            "v-causa": (lambda b: b["dados"]["ligacoes"].append({"id": "l9", "de": "recusa", "para": "atraso"}), "DSL_ESQUEMA_INVALIDO"),
            "v-decisao": (lambda b: b["dados"]["ramos"].append({"id": "r9", "de": "saldo-ok", "para": "recusar", "rotulo": "x"}), None),
            "v-fluxo": (lambda b: [e.update(natureza="transformacao") for e in b["dados"]["etapas"] if e["natureza"] == "destino"], None),
            "v-matriz": (lambda b: b["dados"]["itens"][0].update(x=1.4), "DSL_ESQUEMA_INVALIDO"),
            "v-espectro": (lambda b: b["dados"]["itens"][0].pop("posicao"), "DSL_ESQUEMA_INVALIDO"),
            "v-antes": (lambda b: b["dados"]["mudancas"][0].update(de="d1"), "DSL_REFERENCIA_INVALIDA"),
            "v-tempo": (lambda b: b["dados"]["eventos"][0].pop("quando"), "DSL_ESQUEMA_INVALIDO"),
            "v-codigo": (lambda b: b["dados"]["anotacoes"][0].update(fim=40), "DSL_ESQUEMA_INVALIDO"),
        }
        for bid, (mutar, codigo) in casos.items():
            with self.subTest(bid):
                self.falha(lambda d, m=mutar, i=bid: m(bloco(d, i)), codigo)

    def test_mensagens_especificas(self):
        e = self.falha(lambda d: bloco(d, "v-decisao")["dados"]["ramos"].append(
            {"id": "r9", "de": "saldo-ok", "para": "recusar", "rotulo": "x"}))
        self.assertIn("único pai", e.dica)
        e = self.falha(lambda d: bloco(d, "v-causa")["dados"]["ligacoes"].append({"id": "l9", "de": "recusa", "para": "atraso"}))
        self.assertIn("ciclo", e.mensagem)
        e = self.falha(lambda d: bloco(d, "v-codigo")["dados"]["anotacoes"][0].update(fim=40))
        self.assertIn("6 linhas", e.dica)
        self.assertEqual(e.caminho, "secoes[2].blocos[4].dados.anotacoes[0].fim")
        e = self.falha(lambda d: bloco(d, "v-matriz")["dados"]["itens"][0].update(x=1.4))
        self.assertIn("conceituais", e.dica)
        e = self.falha(lambda d: bloco(d, "v-fluxo")["dados"]["fluxos"][0].update(de="entrada"), "DSL_REFERENCIA_INVALIDA")
        self.assertEqual(e.caminho, "secoes[1].blocos[4].dados.fluxos[0].de")
        e = self.falha(lambda d: bloco(d, "v-anatomia")["dados"]["partes"].append({"id": "api", "rotulo": "Outra"}), "DSL_ID_DUPLICADO")

    def test_diagrama(self):
        self.falha(lambda d: bloco(d, "fluxo-saque")["arestas"].append({"de": "cli", "para": "zzz"}), "DSL_REFERENCIA_INVALIDA")
        self.falha(lambda d: bloco(d, "fluxo-saque")["arestas"].append({"de": "cli", "para": "api"}), "DSL_ID_DUPLICADO")
        doc = copy.deepcopy(BASE)
        with self.assertRaises(ErroDSL) as ctx:
            canvas_dsl.validar_documento(doc, nos_existentes={"servico:enginex-wallet", "endpoint:post-withdraw"})
        self.assertEqual(ctx.exception.codigo, "DSL_REFERENCIA_INVALIDA")

    def test_roteiro(self):
        e = self.falha(lambda d: d["roteiro"]["cenas"][0]["passos"][0]["operacoes"][0]["alvo"].update(no="fila"),
                       "DSL_REFERENCIA_INVALIDA")
        self.assertEqual(e.caminho, "roteiro.cenas[0].passos[0].operacoes[0].alvo.no")
        e = self.falha(lambda d: d["roteiro"]["cenas"][0]["passos"][2]["operacoes"][3]["opcoes"][0].update(passo="retry"),
                       "DSL_REFERENCIA_INVALIDA")
        self.falha(lambda d: d["roteiro"]["cenas"][0]["passos"][1].update(id="p1"), "DSL_ID_DUPLICADO")
        self.falha(lambda d: d["roteiro"]["cenas"][0]["passos"][0]["operacoes"][0]["alvo"].update(bloco="v-anatomia"),
                   "DSL_REFERENCIA_INVALIDA")
        self.falha(lambda d: d["roteiro"]["cenas"][0]["passos"][0]["operacoes"].append({"op": "teleportar"}))
        self.falha(lambda d: d["roteiro"]["cenas"][0]["passos"][1]["operacoes"][1].update(estado="feliz"))
        self.falha(lambda d: d["roteiro"]["cenas"][0]["passos"][2]["operacoes"][1]["alvo"].update(aresta="svc->led"),
                   "DSL_REFERENCIA_INVALIDA")

    # ------------------------------------------------------------ coreografia (ocultar, enquadrar, comentar)

    def coreografia(self, *ops_por_passo, cena_extra=None):
        doc = copy.deepcopy(BASE)
        passos = [{"id": f"c{i + 1}", "explicacao": f"passo {i + 1}", "operacoes": list(ops)} for i, ops in enumerate(ops_por_passo)]
        doc["roteiro"]["cenas"].append({"id": "coreo", "titulo": "Coreografia", "passos": passos})
        if cena_extra:
            doc["roteiro"]["cenas"].append(cena_extra)
        return doc

    def falha_coreo(self, *ops, codigo=None, **kw):
        with self.assertRaises(ErroDSL) as ctx:
            canvas_dsl.validar_documento(self.coreografia(*ops, **kw))
        if codigo:
            self.assertEqual(ctx.exception.codigo, codigo, ctx.exception)
        return ctx.exception

    def test_roteiro_antigo_continua_valido_e_operacoes_novas_aceitas(self):
        self.assertEqual(sem_editoriais(canvas_dsl.validar_documento(copy.deepcopy(BASE))), [])
        no = {"bloco": "fluxo-saque", "no": "api"}
        doc = self.coreografia(
            [{"op": "revelar", "alvo": no, "transicao": "fade", "duracao_ms": 600},
             {"op": "comentar", "id": "nota-api", "alvo": no, "texto": "Recebe o <b>pedido</b>", "transicao": "fade"}],
            [{"op": "enquadrar", "alvos": [no, {"bloco": "fluxo-saque", "aresta": "debito"}], "duracao_ms": 0},
             {"op": "ocultar", "alvo": {"bloco": "fluxo-saque", "aresta": "cli->api"}},
             {"op": "ocultar", "alvo": {"bloco": "fluxo-saque", "no": "erro"}, "transicao": "instantanea"}],
            [{"op": "remover-comentario", "id": "nota-api", "transicao": "fade", "duracao_ms": 5000},
             {"op": "enquadrar-tudo", "bloco": "fluxo-saque", "duracao_ms": 800},
             {"op": "revelar", "alvo": {"bloco": "fluxo-saque", "no": "erro"}}])
        self.assertEqual(sem_editoriais(canvas_dsl.validar_documento(doc)), [])

    def test_transicoes_e_duracoes(self):
        no = {"bloco": "fluxo-saque", "no": "api"}
        base = "roteiro.cenas[1].passos[0].operacoes[0]"
        e = self.falha_coreo([{"op": "ocultar", "alvo": no, "transicao": "fade", "duracao_ms": 5001}])
        self.assertEqual(e.caminho, base + ".duracao_ms")
        self.assertIn("0 e 5000", e.dica)
        self.assertEqual(self.falha_coreo([{"op": "revelar", "alvo": no, "transicao": "fade", "duracao_ms": -1}]).caminho,
                         base + ".duracao_ms")
        self.assertEqual(self.falha_coreo([{"op": "revelar", "alvo": no, "transicao": "fade", "duracao_ms": 1.5}]).caminho,
                         base + ".duracao_ms")
        self.assertEqual(self.falha_coreo([{"op": "ocultar", "alvo": no, "transicao": "girar"}]).caminho, base + ".transicao")
        e = self.falha_coreo([{"op": "ocultar", "alvo": no, "duracao_ms": 300}])
        self.assertEqual(e.caminho, base + ".duracao_ms")
        self.assertIn("fade", e.dica)
        self.falha_coreo([{"op": "ocultar", "alvo": no, "transicao": "instantanea", "duracao_ms": 300}])
        self.assertEqual(self.falha_coreo([{"op": "enquadrar-tudo", "bloco": "fluxo-saque", "duracao_ms": 9000}]).caminho,
                         base + ".duracao_ms")
        self.assertEqual(self.falha_coreo([{"op": "enquadrar", "alvos": [no], "x": 10}]).caminho, base + ".x")

    def test_referencias_das_operacoes_novas(self):
        base = "roteiro.cenas[1].passos[0].operacoes[0]"
        e = self.falha_coreo([{"op": "ocultar", "alvo": {"bloco": "fluxo-saque", "no": "fila"}}], codigo="DSL_REFERENCIA_INVALIDA")
        self.assertEqual(e.caminho, base + ".alvo.no")
        e = self.falha_coreo([{"op": "ocultar", "alvo": {"bloco": "fluxo-saque", "aresta": "a->b"}}], codigo="DSL_REFERENCIA_INVALIDA")
        self.assertEqual(e.caminho, base + ".alvo.aresta")
        self.assertEqual(self.falha_coreo([{"op": "enquadrar", "alvos": []}]).caminho, base + ".alvos")
        e = self.falha_coreo([{"op": "enquadrar", "alvos": [{"bloco": "fluxo-saque", "no": "api"}, {"bloco": "grupos", "no": "g1"}]}],
                             codigo="DSL_REFERENCIA_INVALIDA")
        self.assertEqual(e.caminho, base + ".alvos[1].bloco")
        e = self.falha_coreo([{"op": "enquadrar", "alvos": [{"bloco": "fluxo-saque", "no": "api"}, {"bloco": "fluxo-saque", "no": "zz"}]}],
                             codigo="DSL_REFERENCIA_INVALIDA")
        self.assertEqual(e.caminho, base + ".alvos[1].no")
        e = self.falha_coreo([{"op": "enquadrar", "alvos": [{"bloco": "v-anatomia", "no": "api"}]}], codigo="DSL_REFERENCIA_INVALIDA")
        self.assertEqual(e.caminho, base + ".alvos[0].bloco")
        e = self.falha_coreo([{"op": "enquadrar-tudo", "bloco": "v-anatomia"}], codigo="DSL_REFERENCIA_INVALIDA")
        self.assertEqual(e.caminho, base + ".bloco")
        e = self.falha_coreo([{"op": "comentar", "id": "n1", "alvo": {"bloco": "grupos", "no": "nada"}, "texto": "x"}],
                             codigo="DSL_REFERENCIA_INVALIDA")
        self.assertEqual(e.caminho, base + ".alvo.no")
        self.falha_coreo([{"op": "comentar", "id": "n1", "alvo": {"bloco": "grupos", "no": "g1"}, "texto": " "}])
        self.falha_coreo([{"op": "comentar", "id": "n1", "alvo": {"bloco": "grupos", "no": "g1"}, "texto": "x" * 301}],
                         codigo="DSL_LIMITE_EXCEDIDO")

    def test_ids_de_comentarios(self):
        g1 = {"bloco": "grupos", "no": "g1"}
        e = self.falha_coreo([{"op": "comentar", "id": "n1", "alvo": g1, "texto": "a"}],
                             [{"op": "comentar", "id": "n1", "alvo": g1, "texto": "b"}], codigo="DSL_ID_DUPLICADO")
        self.assertEqual(e.caminho, "roteiro.cenas[1].passos[1].operacoes[0].id")
        e = self.falha_coreo([{"op": "remover-comentario", "id": "fantasma"}], codigo="DSL_REFERENCIA_INVALIDA")
        self.assertEqual(e.caminho, "roteiro.cenas[1].passos[0].operacoes[0].id")
        outra = {"id": "outra", "passos": [{"id": "o1", "explicacao": "x", "operacoes": [
            {"op": "comentar", "id": "de-outra", "alvo": g1, "texto": "a"}]}]}
        e = self.falha_coreo([{"op": "remover-comentario", "id": "de-outra"}], cena_extra=outra, codigo="DSL_REFERENCIA_INVALIDA")
        self.assertIn("nenhum", e.dica)
        # a remoção pode vir antes da declaração no texto do roteiro (ramos), desde que na mesma cena
        doc = self.coreografia([{"op": "remover-comentario", "id": "n2"}], [{"op": "comentar", "id": "n2", "alvo": g1, "texto": "a"}])
        self.assertEqual(sem_editoriais(canvas_dsl.validar_documento(doc)), [])

    def test_exemplos_de_coreografia_validam(self):
        guia = (RAIZ_REAL / "skills" / "kg" / "canvas.md").read_text(encoding="utf-8")
        trecho = guia.split("### Coreografia")[1].split("```json")[1].split("```")[0]
        doc = {"versao": 1, "titulo": "Exemplo do guia", "blocos": [{"id": "pedido", "tipo": "diagrama", "nos": [
            {"id": "api", "rotulo": "API"}, {"id": "fila", "rotulo": "Fila"}, {"id": "legado", "rotulo": "Legado"}],
            "arestas": [{"de": "api", "para": "fila"}, {"de": "api", "para": "legado"}]}],
            "roteiro": {"cenas": [{"id": "c", "passos": json.loads("[" + trecho + "]")}]}}
        canvas_dsl.validar_documento(doc)
        fixture = json.loads((RAIZ_REAL / "tests" / "fixtures" / "canvas" / "coreografia.json").read_text(encoding="utf-8"))
        canvas_dsl.validar_documento(fixture)
