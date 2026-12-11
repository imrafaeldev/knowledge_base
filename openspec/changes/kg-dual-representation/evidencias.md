# Evidências — kg-dual-representation

Registradas em 2026-11-27 no branch `kg/fase-0`. Comandos: `python3 -m unittest discover -s tests -p 'test_kg*.py'` e,
no navegador, `cd tests/viewer && node --test --test-concurrency=1 test_changes.mjs`.

| Requisito / cenário | Evidência |
|---|---|
| Round-trip | `test_kg_toon.IdaEVoltaTest` (português, multilinha, tipos, 1500 casos aleatórios, fixtures da referência) |
| TOON inválido | `test_kg_toon.RecusaTest`; `test_kg_normas.DominioTest.test_toon_truncado_nao_publica` |
| Revisão alterada | `test_kg_normas.ApresentacaoTest.test_toon_mudou_canvas_antigo_bloqueia_aprovacao_ate_regenerar` |
| Requisito omitido | `…test_cenario_omitido_e_apontado_e_o_canvas_valido_anterior_fica` |
| Escrita concorrente | `test_kg_normas.ConcorrenciaTest.test_escritas_concorrentes_da_mesma_base`; `…test_substituir_apresentacao_atual_exige_a_base` |
| Visualização | `tests/viewer/test_changes.mjs` (lista, detalhe, revisões e diff, specs, 390 px, temas, axe, só GET) |

## Regressão

Python: 893 testes, 1 falha anterior a estas Changes. Navegador: 302 de 303 na rodada completa; o caso 10.4 de
`test_experiencia.mjs` estourou o tempo sob carga e travou o arquivo, que rodado sozinho passou 33/33 (e o caso passa
isolado também na `main`).

## Codec e tamanho (tarefa 1.1)

Conferência cruzada com `@toon-format/toon` 4.4.0: 2002 documentos escritos pelo kg foram lidos igualmente pela
referência (2000 byte a byte iguais; 2 diferem só porque ela usa cabeçalho tabular aninhado, fora do subconjunto);
o kg leu 2000 de 2002 saídas dela. `python3 tests/apoio/medir_toon.py` nos dados reais: TOON fica 2–3% **maior** que
JSON compacto e 12–18% menor que JSON indentado (tokens estimados por caracteres/4, sem tokenizador real).

## Auditoria visual dispensada

O ciclo `kg ui` da tarefa `kg-fase0-ui` terminou `bloqueado`: o auditor
`opencode-go/muse-spark-1.3-contributor` respondeu "Insufficient balance". Em 2026-11-27 o usuário **dispensou o
ciclo** para esta entrega. Nenhum outro modelo auditou e **não há aprovação visual**; o que sustenta as tarefas 1.4,
2.1 e 2.2 são os testes de navegador e o axe (`tests/viewer/test_changes.mjs`, capturas em `tests/viewer/saida/`, não
versionadas).
