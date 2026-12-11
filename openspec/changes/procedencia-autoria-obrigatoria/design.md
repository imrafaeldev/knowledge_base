## Context

`mcp._com_por` resolve `por` a partir do argumento ou de `KG_AGENTE`; `modelo.adicionar_no` ignora `por`; `ciclo._registrar` só grava `por` quando existe; `canvas._por` cai em `"desconhecido"`. `fontes.normalizar` já lê o `commit` HEAD do repo.

## Goals / Non-Goals

**Goals:** autoria e sessão em 100% das escritas novas; sinal explícito de fato apoiado em código não commitado.

**Non-Goals:** reconstruir a autoria histórica a partir do git (o autor do commit é a pessoa, não o agente); assinatura criptográfica.

## Decisions

1. **`origem` separado de `ciclo`:** autoria é proveniência, não estado de revisão; manter separado deixa `ciclo` com a semântica atual. Nas arestas o bloco se chama `procedencia`, com a mesma estrutura, porque `origem` já é o nó de saída.
2. **Sessão gerada pelo MCP:** `s-` + 8 hex aleatórios no início do processo. É o que distingue duas conversas do mesmo host. Se o host expõe um id de sessão no ambiente, a instalação pode mapeá-lo para `KG_SESSAO` em evolução futura.
3. **Recusar sem autor** em vez de gravar "desconhecido": o operador é sempre um agente instalado com `KG_AGENTE`; uma escrita anônima indica configuração errada, e o erro a revela.
4. **Estado do worktree via `git status --porcelain -- <arquivo>`**, uma chamada por fonte nova (já há `git rev-parse` em `commit_head`), também em repositório sem commits; arquivo ignorado (`!!`) não recebe `naoCommitado`, só um aviso na resposta; em `verificar_fontes`, só para fontes já marcadas `naoCommitado`, para não pagar o custo em todas.
5. **Consulta por sessão** varre nós, arestas e históricos de canvases; não precisa de índice para o tamanho atual.

## Risks / Trade-offs

- [Quebra de scripts que escrevem sem autor] → mensagem com a dica exata; `tests/kg_apoio.py` define `KG_AGENTE=teste`.
- [Histórico limitado a 10 entradas perde sessões antigas] → `origem` guarda sempre a criação e a última atualização, mesmo quando o histórico é truncado.

## Migration Plan

A primeira `kg manutencao` depois da mudança completa `origem` dos itens existentes com `desconhecido`; commitar esse resultado separado do código.
