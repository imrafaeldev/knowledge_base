## 1. Modelo e configuração

- [x] 1.1 Aceitar `ciclo.propagacao` e `ciclo.profundidadePropagacao` em `validar_schema` (tipos do vocabulário, valores `origem|destino|ambos`, inteiro ≥ 0) e verificar com teste em `tests/test_kg_modelo.py` que configuração inválida falha
- [x] 1.2 Validar o formato de `ciclo.suspeitoPor` (lista de ids existentes) e `ciclo.statusAntesSuspeita` (status válido) em `_validar_ciclo` e confirmar que `kg validar` passa sobre `data/enginex`
- [x] 1.3 Declarar o padrão de propagação em `knowledge/schema.json` e verificar que `kg validar` aceita a semente

## 2. Propagação

- [x] 2.1 Implementar `ciclo.propagar_suspeita(grafo, origem_id, schema, agora)` (arestas tocadas + nós dependentes, limite de saltos, ignora obsoletos) com testes dos cenários "regra alterada", "relação genérica" e "profundidade limitada"
- [x] 2.2 Chamar a propagação em `modelo.revalidar_item` (`alterado`, `invalido`) e em `modelo.atualizar_no` quando ele conta como `alterado`, devolvendo `suspeitasPropagadas`; teste em `tests/test_kg_ciclo.py`
- [x] 2.3 Chamar a propagação em `busca.verificar_fontes` para cada item que passa a suspeito e incluir `propagadas` no relatório de `kg manutencao`; teste com fonte alterada em fixture

## 3. Retirada

- [x] 3.1 Implementar a retirada em `revalidar_item` com `inalterado` (remove `suspeitoPor`, restaura status) e testar "alarme falso" e "dependente com outra divergência"

## 4. Canvas e saída

- [x] 4.1 Calcular `apoioSuspeito` em `canvas.resumo`/`canvas_obter` e testar em `tests/test_kg_canvas.py` que o arquivo do canvas não é regravado
- [x] 4.2 Mostrar o selo "apoio suspeito" no cabeçalho do leitor com a lista de nós e verificar em `tests/viewer/test_canvas.mjs`
- [x] 4.3 Incluir `suspeitosPorPropagacao` em `kg saude` e documentar a propagação no README e em `skills/kg/SKILL.md`; rodar a suíte Python completa

## 5. Revisão cruzada

- [x] 5.1 Guardar a causa por origem em `ciclo.suspeitoPor` (`{id, causa, em, por?, sessao?}`, validado em `_validar_ciclo`) e retirar só a suspeita de causa `fonte alterada`; atualizar delta de spec e design com o cenário "origem alterada e depois confirmada inalterada não retira"
- [x] 5.2 Não gravar a propagação em `ciclo.historico`; `kg sessao` lê `suspeitaPropagada` de `suspeitoPor`
- [x] 5.3 Testes de duas origens, estouro de `historicoMaximo`, `verificar-fontes` duas vezes e suspeito legado (`statusAntesSuspeita = "suspeito"`); nota de migração no README
