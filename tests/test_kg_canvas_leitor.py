import json
import shutil
import subprocess
import sys
import urllib.error
import urllib.request

from kg_apoio import PROJETO, RAIZ_REAL, SCRIPT, WorkspaceTeste
from test_kg_servidor import porta_livre

sys.path.insert(0, str(RAIZ_REAL / "scripts"))
from kglib import canvas_dsl  # noqa: E402
from kglib.canvas_dsl import ErroDSL  # noqa: E402


def doc(**extra):
    d = {"versao": 1, "titulo": "Leitura", "blocos": [{"id": "a", "tipo": "markdown", "texto": "saque pendente"}]}
    d.update(extra)
    return d


class CamposLeituraTest(WorkspaceTeste):
    def falha(self, d):
        with self.assertRaises(ErroDSL) as ctx:
            canvas_dsl.validar_documento(d)
        return ctx.exception

    def test_apresentacao_e_semantica_validas(self):
        canvas_dsl.validar_documento(doc(apresentacao={"perfil": "guiado"}, semantica={"termos": [
            {"texto": "saque", "papel": "conceito"}, {"texto": "saque pendente", "papel": "risco"}]}))

    def test_termo_repetido_ignorando_caixa_e_acento(self):
        e = self.falha(doc(semantica={"termos": [{"texto": "Validação", "papel": "conceito"},
                                                  {"texto": "validacao", "papel": "mecanismo"}]}))
        self.assertEqual((e.codigo, e.caminho), ("DSL_ID_DUPLICADO", "semantica.termos[1].texto"))

    def test_papel_e_formato(self):
        self.assertEqual(self.falha(doc(semantica={"termos": [{"texto": "x y", "papel": "dica"}]})).caminho,
                         "semantica.termos[0].papel")
        self.assertEqual(self.falha(doc(semantica={"termos": [{"texto": "a\nb", "papel": "risco"}]})).caminho,
                         "semantica.termos[0].texto")
        self.assertEqual(self.falha(doc(semantica={"termos": [{"texto": "x", "papel": "risco"}]})).caminho,
                         "semantica.termos[0].texto")
        self.assertEqual(self.falha(doc(semantica={"termos": [], "cor": "red"})).caminho, "semantica.cor")
        self.assertEqual(self.falha(doc(apresentacao={"perfil": "slides"})).caminho, "apresentacao.perfil")
        muitos = [{"texto": f"termo {i}", "papel": "conceito"} for i in range(25)]
        self.assertEqual(self.falha(doc(semantica={"termos": muitos})).codigo, "DSL_LIMITE_EXCEDIDO")

    def test_patch_substitui_esvazia_e_remove(self):
        p = self.tmp / "d.json"
        p.write_text(json.dumps(doc(semantica={"termos": [{"texto": "saque", "papel": "conceito"}]})), encoding="utf-8")
        self.kg("canvas", "criar", "--de-json", str(p))
        p.write_text(json.dumps({"semantica": {"termos": []}}), encoding="utf-8")
        c = self.kg_json("canvas", "atualizar", "leitura", "--revisao", "1", "--de-json", str(p))["canvas"]
        self.assertEqual(c["semantica"], {"termos": []})
        p.write_text(json.dumps({"semantica": None}), encoding="utf-8")
        c = self.kg_json("canvas", "atualizar", "leitura", "--revisao", "2", "--de-json", str(p))["canvas"]
        self.assertNotIn("semantica", c)

    def test_id_reservado(self):
        p = self.tmp / "d.json"
        p.write_text(json.dumps(doc(titulo="Índice")), encoding="utf-8")
        r = self.kg("canvas", "criar", "--de-json", str(p), "--json", esperar=1)
        self.assertEqual(json.loads(r.stderr)["codigo"], "CANVAS_ID_INVALIDO")


class RotasCanvasTest(WorkspaceTeste):
    def setUp(self):
        super().setUp()
        shutil.copytree(RAIZ_REAL / "knowledge" / "viewer", self.tmp / "knowledge" / "viewer")
        self.porta = porta_livre()
        self.proc = subprocess.Popen([sys.executable, str(SCRIPT), "servir", "--porta", str(self.porta), "--host", "127.0.0.1"],
                                     env=self.env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        self.proc.stdout.readline()

    def tearDown(self):
        self.proc.terminate()
        self.proc.communicate(timeout=5)
        super().tearDown()

    def get(self, rota):
        with urllib.request.urlopen(f"http://127.0.0.1:{self.porta}{rota}", timeout=5) as r:
            return r.status, r.headers.get("Content-Type"), r.headers.get("Cache-Control"), r.read().decode("utf-8")

    def status(self, rota):
        try:
            return self.get(rota)[0]
        except urllib.error.HTTPError as e:
            e.close()
            return e.code

    def test_indice_documento_e_404(self):
        self.assertEqual(json.loads(self.get("/canvas/indice.json")[3]), [])
        p = self.tmp / "d.json"
        p.write_text(json.dumps(doc()), encoding="utf-8")
        self.kg("canvas", "criar", "--de-json", str(p))
        _, tipo, cache, corpo = self.get("/canvas/indice.json")
        self.assertIn("application/json", tipo)
        self.assertEqual(cache, "no-store")
        self.assertEqual(json.loads(corpo)[0]["id"], "leitura")
        self.assertEqual(json.loads(self.get("/canvas/leitura.json")[3])["revisao"], 1)
        for rota in ("/canvas/nao-existe.json", "/canvas/../graph.json", "/canvas/%2e%2e/graph.json", "/canvas/A.json",
                     "/canvas/.canvas.lock"):
            self.assertEqual(self.status(rota), 404, rota)
        self.assertEqual(self.status("/canvas.html"), 200)

    def test_textos_iguais_aos_da_cli(self):
        self.assertEqual(json.loads(self.get("/canvas/textos.json")[3]), [])
        p = self.tmp / "d.json"
        p.write_text(json.dumps(doc()), encoding="utf-8")
        self.kg("canvas", "criar", "--de-json", str(p))  # servidor no ar: aparece sem reiniciar
        _, tipo, cache, corpo = self.get("/canvas/textos.json")
        self.assertIn("application/json", tipo)
        self.assertEqual(cache, "no-store")
        cli = self.kg_json("canvas", "textos")
        self.assertEqual(json.loads(corpo), cli)
        self.assertEqual(cli[0]["id"], "leitura")
        self.assertEqual(set(cli[0]), {"id", "titulo", "descricao", "tags", "estado", "nos", "texto", "secoes"})
        self.assertEqual(json.loads(self.get(f"/{PROJETO}/canvas/textos.json")[3]), cli)

    def test_escrita_recusada(self):
        req = urllib.request.Request(f"http://127.0.0.1:{self.porta}/canvas/textos.json", data=b"{}", method="POST")
        with self.assertRaises(urllib.error.HTTPError) as ctx:
            urllib.request.urlopen(req, timeout=5)
        self.assertEqual(ctx.exception.code, 405)
        ctx.exception.close()
        req = urllib.request.Request(f"http://127.0.0.1:{self.porta}/canvas/indice.json", data=b"{}", method="POST")
        with self.assertRaises(urllib.error.HTTPError) as ctx:
            urllib.request.urlopen(req, timeout=5)
        self.assertEqual(ctx.exception.code, 405)
        ctx.exception.close()


class CitadosTest(WorkspaceTeste):
    def test_citados_inclui_blocos_e_ignora_ids_locais(self):
        import sys
        sys.path.insert(0, str(RAIZ_REAL / "scripts"))
        from kglib import canvas
        vis = json.loads((RAIZ_REAL / "tests" / "fixtures" / "canvas" / "visuais.json").read_text(encoding="utf-8"))
        self.assertEqual(canvas.nos_citados(vis), ["servico:enginex-wallet", "endpoint:post-withdraw", "regra-negocio:saque-exige-kyc"])
        nucleo = json.loads((RAIZ_REAL / "tests" / "fixtures" / "canvas" / "nucleo.json").read_text(encoding="utf-8"))
        self.assertIn("endpoint:legado", canvas.nos_citados(nucleo), "nó citado só no bloco grafo")


class ApresentacaoTest(WorkspaceTeste):
    def test_foco_novo_e_perfil_legado(self):
        self.assertEqual([a for a in canvas_dsl.validar_documento(doc(apresentacao={"foco": True}, nos=[])) if "apresentacao" in a["caminho"]], [])
        avisos = canvas_dsl.validar_documento(doc(apresentacao={"perfil": "guiado"}))
        aviso = next(a for a in avisos if a["caminho"] == "apresentacao.perfil")
        self.assertIn('"foco": true', aviso["mensagem"])
        with self.assertRaises(ErroDSL) as ctx:
            canvas_dsl.validar_documento(doc(apresentacao={"perfil": "guiado", "foco": True}))
        self.assertEqual((ctx.exception.codigo, ctx.exception.caminho), ("DSL_ESQUEMA_INVALIDO", "apresentacao.perfil"))
        with self.assertRaises(ErroDSL) as ctx:
            canvas_dsl.validar_documento(doc(apresentacao={"foco": "sim"}))
        self.assertEqual(ctx.exception.caminho, "apresentacao.foco")

    def test_canvases_reais_com_perfil_continuam_validos(self):
        p = self.tmp / "d.json"
        p.write_text(json.dumps(doc(apresentacao={"perfil": "explorar"})), encoding="utf-8")
        r = self.kg_json("canvas", "criar", "--de-json", str(p))
        self.assertTrue(any(a["caminho"] == "apresentacao.perfil" for a in r["avisos"]))
