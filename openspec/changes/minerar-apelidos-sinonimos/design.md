## Context

Apelidos (`modelo._apelidos`, `_validar_apelidos`) e sinônimos (`erros_sinonimos`, `servico._sinonimos`) já existem e são usados pela busca. O MCP é um processo por sessão do agente (stdio), então guardar estado de sessão em memória é natural. O `schema.json` dos dados hoje é só lido.

## Goals / Non-Goals

**Goals:** multiplicar a cobertura de apelidos sem poluir a busca; transformar as falhas de busca dos agentes em correções.

**Non-Goals:** traduzir automaticamente com modelo de linguagem; aplicar sugestões sem o agente.

## Decisions

1. **Aplicar só o que é quase certo** (título anterior, sigla explícita, expansão de sigla do léxico). Traduções ficam como sugestão: um apelido errado tem o peso do título e prejudica o ranking.
2. **Léxico embutido pequeno** em `apelidos.py` (≈150 pares PT↔EN de vocabulário de software e do domínio: saque/withdrawal, carteira/wallet, aposta/bet, saldo/balance, jogador/player...) + grupos de `sinonimos` do projeto. Fácil de auditar e testar; sem dependências.
3. **Lacunas por sessão em memória** no processo MCP (lista limitada a 50 consultas, expira em 30 min). Nada é persistido: o sinal só faz sentido dentro da mesma tarefa. A CLI não guarda lacunas (cada chamada é um processo).
4. **Remoção explícita é memória:** `remover_apelidos` grava o termo em `apelidosRejeitados` do nó, consultado pela geração.
5. **Escrita do schema** reutiliza `armazenamento.gravar_atomico` com trava própria (`.schema.lock`), e só a chave `sinonimos` pode ser alterada por essa ferramenta.

## Risks / Trade-offs

- [Título anterior irrelevante após uma correção de digitação] → não gerar quando a distância de edição entre títulos for ≤ 2.
- [Agentes editarem sinônimos de forma conflitante] → validação de unicidade e escrita atômica; o histórico do git mostra quem mudou.
