# Registrar o que a tarefa descobriu

Ao terminar, grave o conhecimento não trivial num único lote atômico:

1. Reúna os fatos novos (com fonte) e as arestas que os ligam a nós existentes.
2. Envie tudo numa só chamada `kg_record`: `create_node` (com `sources` e `task`), `link` (com `description` de por
   que e como), `update_node` e `revalidate`. Use `ref` (`"$nome"`) para ligar um nó novo dentro do próprio lote.
   `simulate: true` confere sem gravar; nada é gravado pela metade — corrija cada erro pelo caminho e reenvie.
3. Números medidos? Registre com `kg_measure` (métrica do catálogo `kg_metrics`), para ficarem consultáveis.
4. Se medições viraram gráfico de canvas, o bloco pode ler `medicoes` direto do grafo (sem redigitar).

Os resources anexados trazem o que já está gravado nesta tarefa; atualize o que existir em vez de duplicar
(`kg_merge` funde quase gêmeos; `distinctFrom` declara fatos diferentes).
