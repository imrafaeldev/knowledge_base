"""Codec TOON (spec kg-dual-representation, "Contrato TOON determinístico")."""

import json
import random
import unittest

from kg_apoio import RAIZ_REAL
from normas_apoio import contrato

from kglib import toon
from kglib.normas import modelo

FIXTURES = RAIZ_REAL / "tests" / "fixtures" / "toon"


class IdaEVoltaTest(unittest.TestCase):
    def conferir(self, valor):
        texto = toon.codificar(valor)
        lido = toon.decodificar(texto)
        self.assertEqual(json.dumps(lido, ensure_ascii=False), json.dumps(valor, ensure_ascii=False), texto)
        self.assertEqual(toon.codificar(lido), texto, "representação canônica estável")
        return texto

    def test_arrays_multilinha_e_portugues(self):
        c = modelo.normalizar_contrato(contrato(design="Linha um\nLinha dois: ação, \"aspas\" e \\ barra\n\n- item"))
        c["escopo"] = ["conciliação diária", "vírgula, dois: pontos", " espaço ".strip(), "true", "null", "007", "-1",
                       "[colchete]", "{chave}", "emoji 🚀 e ñ", "tab\taqui"]
        self.conferir(c)

    def test_tipos_sao_preservados(self):
        valor = {"i": 1, "r": 1.0, "n": -3, "d": 2.5, "grande": 1e21, "pequeno": 1e-9, "b": True, "f": False,
                 "z": None, "vazio": "", "texto1": "1", "textoTrue": "true", "lista": [], "obj": {},
                 "chave com espaço": [1, "1", None, True, 1.5]}
        texto = self.conferir(valor)
        self.assertIn("r: 1.0", texto)
        self.assertIsInstance(toon.decodificar(texto)["r"], float)
        self.assertIsInstance(toon.decodificar(texto)["i"], int)

    def test_formas_tabular_lista_e_aninhada(self):
        texto = self.conferir({"usuarios": [{"id": 1, "nome": "Ana"}, {"id": 2, "nome": "Bia"}],
                               "mistos": [1, {"a": {"b": [1, 2]}}, [3, [4]], {}, "x: y",
                                          {"t": [{"k": 1}, {"k": 2}], "u": 2}, {"l": [{"a": 1}, [1]], "m": 1}]})
        self.assertIn("usuarios[2]{id,nome}:", texto)

    def test_raizes(self):
        for valor in ([1, 2], [{"a": 1}], "texto", 5, None, [], {}):
            with self.subTest(valor=valor):
                self.assertEqual(toon.decodificar(toon.codificar(valor)), valor)

    def test_aleatorio(self):
        sorte = random.Random(7)
        alfabeto = 'ab ,:"\\[]{}-#\néç🚀0123456789.truenull'

        def gerar(nivel=0):
            tipo = sorte.randrange(8 if nivel < 3 else 5)
            if tipo == 0:
                return "".join(sorte.choice(alfabeto) for _ in range(sorte.randrange(8)))
            if tipo == 1:
                return sorte.randrange(-10**12, 10**12)
            if tipo == 2:
                return sorte.random() * 1000 - 500
            if tipo == 3:
                return sorte.choice([True, False, None])
            if tipo == 4:
                return sorte.choice(["", "true", "05", "-", "- x", "1e5"])
            if tipo in (5, 6):
                return {gerar_chave(): gerar(nivel + 1) for _ in range(sorte.randrange(4))}
            return [gerar(nivel + 1) for _ in range(sorte.randrange(4))]

        def gerar_chave():
            return "".join(sorte.choice("abç _.:\"0") for _ in range(sorte.randrange(1, 5)))

        for i in range(1500):
            with self.subTest(i=i):
                self.conferir({"v": gerar(), "w": [gerar(), gerar()]})

    def test_fixtures_gravadas_sao_estaveis(self):
        arquivos = sorted(FIXTURES.glob("*.toon"))
        self.assertTrue(arquivos)
        for f in arquivos:
            with self.subTest(f=f.name):
                esperado = json.loads(f.with_suffix(".json").read_text(encoding="utf-8"))
                texto = f.read_text(encoding="utf-8")
                self.assertEqual(toon.decodificar(texto), esperado)
                self.assertEqual(toon.codificar(esperado), texto)


class RecusaTest(unittest.TestCase):
    def recusar(self, texto, trecho="linha"):
        with self.assertRaises(toon.ErroTOON) as ctx:
            toon.decodificar(texto)
        self.assertIn(trecho, ctx.exception.caminho + ctx.exception.mensagem)
        return ctx.exception

    def test_documento_truncado_aponta_a_linha(self):
        texto = toon.codificar({"itens": [{"id": 1}, {"id": 2}, {"id": 3}]})
        cortado = "\n".join(texto.split("\n")[:2]) + "\n"
        self.recusar(cortado, "truncado")
        self.recusar("a[3]: 1,2\n", "declara 3")
        self.recusar('a: "sem fim\n', "aspas")

    def test_ambiguidades_e_estrutura_invalida(self):
        for texto in ("a: 1\na: 2\n", "a: 05\n", " a: 1\n", "a:\n   b: 1\n", "a:\n\tb: 1\n", "a: 1\n\nb: 2\n",
                      "a: 1 \n", "a[1]: 1,2\n", "a[2]{x,x}:\n  1,2\n  3,4\n", "a[1]{x,y}:\n  1\n", "a: \"x\" y\n",
                      "a: \\q\n", 'a: "\\q"\n', "a: x: y\n", "a: [1]\n", "a: 1\n    b: 2\n", "[1]: 1\nsobra: 1\n",
                      "a[01]: 1\n", "a[1]:\n  1\n", "a[1]:\n  - 1\n  - 2\n", "a: 1\r\n", "a b: 1\n", "a:1\n"):
            with self.subTest(texto=texto):
                self.recusar(texto)

    def test_limites_e_valores_nao_representaveis(self):
        profundo = {}
        atual = profundo
        for _ in range(40):
            atual["a"] = {}
            atual = atual["a"]
        for valor in (profundo, {"a": float("nan")}, {"a": "\x00"}, {"a": "\ud800"}, {1: 2}, {"a": object()},
                      {"a": "x" * (toon.LIMITE_BYTES + 1)}):
            with self.subTest(valor=str(valor)[:40]):
                with self.assertRaises(toon.ErroTOON):
                    toon.codificar(valor)
        with self.assertRaises(toon.ErroTOON):
            toon.decodificar("a" * (toon.LIMITE_BYTES + 1))


if __name__ == "__main__":
    unittest.main()
