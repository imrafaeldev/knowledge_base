## Context

Tarefas hoje são só a tag `tarefa-<id>` (`modelo.tag_tarefa`), usada em filtros de busca, pendências e no visualizador. O grafo é um arquivo canônico (`graph.json`) com escrita atômica por `armazenamento.transacao`. O kg não tem modelo de linguagem: a síntese precisa ser escrita pelo agente.

## Goals / Non-Goals

**Goals:** fechar a tarefa em uma chamada atômica; preservar o histórico; não quebrar quem depende dos nós da tarefa.

**Non-Goals:** escrever a síntese automaticamente; consolidar canvases (eles já são a explicação durável da tarefa).

## Decisions

1. **Registro dentro do `graph.json`**, não em arquivo separado: mantém o requisito de arquivo único e canônico e a atomicidade com as mudanças de nós.
2. **Dossiê separado do encerramento** (duas chamadas): o agente precisa ler o material antes de escrever a síntese; juntar as duas obrigaria a mandar a síntese sem ter visto o dossiê.
3. **Critério de absorção conservador:** só `pesquisa`/`conceito` e só sem arestas específicas para fora. `relacionado-a` para fora é redirecionado para a síntese (preserva a ligação, perde pouco).
4. **`consolidadoEm` em vez de `fundidoEm`:** semânticas diferentes (vários nós viram um resumo, não "o mesmo nó com outro nome"); se a mudança `detectar-nos-duplicados` existir, os dois campos convivem e `kg_mostrar` trata ambos como redirecionamento.
5. **Tarefa aberta implícita**: não exige um comando de abertura (os agentes já usam `tarefa` em cada gravação).

## Risks / Trade-offs

- [Síntese pobre que apaga nuances] → absorvidos ficam no arquivo e o `kg_mostrar` da síntese lista `absorveu: [...]`; um agente pode reabrir lendo os absorvidos com `incluir_obsoletos`.
- [Registro de tarefas antigas] → tarefas existentes (tags `tarefa-*`) são registradas como `aberta` na primeira `kg manutencao` após a mudança, com `abertaEm` = criação do nó mais antigo da tag.
