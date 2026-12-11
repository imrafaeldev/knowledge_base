# Evidências — kg-openspec-migration

Registradas em 2026-11-27 no branch `kg/fase-0`. Comandos: `python3 -m unittest discover -s tests -p 'test_kg*.py'` e,
no navegador, `cd tests/viewer && node --test --test-concurrency=1 test_changes.mjs`.

| Requisito / cenário | Evidência |
|---|---|
| Capacidade aninhada | `test_kg_importacao.AplicacaoTest.test_capacidade_aninhada_preserva_identidade_e_estrutura` |
| Histórico sem prova | `…test_historico_sem_prova_nao_vira_conformidade_nem_aprovacao` |
| Simulação | `test_kg_importacao.SimulacaoTest` |
| Reimportação | `…test_reimportar_o_mesmo_snapshot_nao_duplica` |
| Conflito de origem | `…test_requisito_modificado_nativamente_exige_resolucao` |
| Harness incompleto | `test_kg_importacao.CutoverTest.test_harness_incompleto_mantem_a_fase_incompleta` |
| Cutover aprovado | `…test_cutover_exige_pessoa_e_pode_ser_revertido_sem_remover_nada` (dados de teste) |

## Inventário e dogfooding (1.1 e 1.4), sobre cópia descartável deste repositório

Medido antes de marcar as tarefas destas seis Changes e de criar estes documentos (depois disso são 367 tarefas
marcadas e 39 lacunas, as 7 novas sendo os próprios documentos de evidência): 277 arquivos, 15 capacidades, 130 requisitos, 208 cenários, 37 Changes ativas e 7 arquivadas, 257 deltas, 462
cenários em deltas, 394 tarefas (332 marcadas). `kg migrar conferir` bateu todas as contagens; 0 erros e 0 conflitos.
32 lacunas: 23 trechos não mapeados (sobretudo o "Purpose" de capacidades novas em deltas), 5 PNGs, 3 arquivos fora do
modelo e 1 cenário omitido numa modificação (`unify-canvas-reading`, o mesmo que o `openspec validate --strict` acusa).
Originais preservados byte a byte. Changes importadas ficam sem classificação, aprovação ou verificação.

**Nenhum dado real foi migrado** e o **cutover não foi feito**: ele depende de verificação nativa das seis Changes e da
sua aprovação. O OpenSpec continua sendo a autoridade.
