# Registrar o que a tarefa descobriu

Ao terminar, grave o conhecimento não trivial num único lote atômico:

1. Reúna os fatos novos (com fonte) e as arestas que os ligam a nós existentes.
2. Envie tudo numa só chamada `kg_registrar`: `criar_no` (com `fontes` e `tarefa`), `ligar` (com descrição de por
   que e como), `atualizar_no` e `revalidar`. Use `ref` (`"$nome"`) para ligar um nó novo dentro do próprio lote.
   `simular: true` confere sem gravar; nada é gravado pela metade — corrija cada erro pelo caminho e reenvie.
3. Números medidos? Registre com `kg_medir` (métrica do catálogo `kg_metricas`), para ficarem consultáveis.
4. Se medições viraram gráfico de canvas, o bloco pode ler `medicoes` direto do grafo (sem redigitar).

Os resources anexados trazem o que já está gravado nesta tarefa; atualize o que existir em vez de duplicar
(`kg_fundir` funde quase gêmeos; `distinto_de` declara fatos diferentes).
