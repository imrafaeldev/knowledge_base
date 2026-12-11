## Why

Ao terminar uma tarefa, um agente registra em média vários nós e arestas. Hoje cada um é uma chamada separada (`kg_adicionar_no`, depois `kg_ligar`), cada uma com sua escrita do `graph.json`. Se a terceira falha (fonte inexistente, segredo detectado, tipo inválido), o grafo fica pela metade: nós criados sem as arestas que os explicam. O protocolo exige que todo nó novo seja ligado a um existente, mas nada garante isso, e o enginex tem nós ilhados. Além disso, cada chamada custa uma ida e volta e uma resposta inteira no contexto do agente.

## What Changes

- Nova ferramenta `kg_registrar` (CLI `kg registrar --de-json lote.json`) que aplica, numa **única transação**, uma lista de operações: criar nós, atualizar nós, ligar e revalidar.
- **Referências locais:** um nó novo pode ter `ref` (`"$saque"`) e ser usado como origem ou destino de arestas do mesmo lote antes de existir.
- **Tudo ou nada:** o lote é validado inteiro antes de gravar. Qualquer erro cancela tudo, e a resposta lista **todos** os erros com o caminho da operação (`operacoes[3].fontes[0]`), o código e a dica, para o agente corrigir de uma vez.
- **Sem ilhas por construção:** um nó criado no lote que termine sem nenhuma aresta (dentro do lote ou já existente) faz o lote falhar com `NO_ILHADO`, a não ser que a operação declare `ilhado_permitido` com motivo.
- `tarefa` e `por` podem ser definidos uma vez para o lote inteiro.
- `simular: true` valida e devolve o resultado que seria gravado, sem gravar.
- Resposta compacta: ids criados (com o mapeamento `ref → id`), ids alterados e avisos, sem os objetos completos.

## Capabilities

### New Capabilities

(nenhuma)

### Modified Capabilities

- `grafo-conhecimento/modelo`: escrita em lote atômica com referências locais e verificação de nós ilhados.
- `conhecimento-canvas/integracao-agentes`: nova ferramenta `kg_registrar` com resposta compacta.

## Impact

- Novo `scripts/kglib/lote.py` (validação de todas as operações sobre uma cópia do grafo, resolução de refs, checagem de ilhas); usa `modelo.adicionar_no`, `atualizar_no`, `ligar`, `revalidar_item` dentro de uma `armazenamento.transacao`.
- `scripts/kglib/servico.py`, `scripts/kglib/mcp.py`, `scripts/kg.py`.
- Skill: o passo "ao terminar" passa a recomendar um único `kg_registrar`.
- Testes: novo `tests/test_kg_lote.py`, `tests/test_kg_mcp.py`.
