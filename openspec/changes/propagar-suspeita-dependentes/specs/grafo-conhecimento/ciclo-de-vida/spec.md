## ADDED Requirements

### Requirement: Propagação de suspeita a dependentes
Quando um item passa ao status `suspeito` por mudança de fonte, ou é revalidado como `alterado` ou `invalido`, o sistema SHALL marcar como `suspeito` cada aresta não obsoleta que o tenha como origem ou destino e cada nó dependente alcançado por uma relação configurada para propagar. A direção de dependência de cada tipo de relação MUST vir de `ciclo.propagacao` no `schema.json` do projeto; sem essa configuração, vale o padrão: o nó de **origem** fica suspeito quando o **destino** muda, para `depende-de`, `implementa`, `aplica-regra`, `decidido-por`, `consome` e `chama`. `relacionado-a` e `parte-de` MUST NOT propagar para nós. A propagação MUST parar em `ciclo.profundidadePropagacao` saltos (padrão 1). Cada item marcado MUST registrar a divergência `dependencia: <id da origem>` e, em `ciclo.suspeitoPor`, a origem com a causa (`fonte alterada`, `revalidado alterado`, `revalidado invalido` ou `conteúdo atualizado`), o instante e, quando houver, o autor e a sessão; MUST preservar nível, sequência estável, próxima revisão e o `historico` (a propagação não é revalidação e MUST NOT acrescentar entrada ao histórico). Itens `obsoleto` MUST NOT ser marcados.

#### Scenario: Regra alterada torna suspeito o serviço que a aplica
- **WHEN** `regra-negocio:saque-exige-kyc` é revalidada como `alterado` e existe a aresta `servico:enginex-wallet|aplica-regra|regra-negocio:saque-exige-kyc`
- **THEN** a aresta e o nó `servico:enginex-wallet` ficam `suspeito`, com a divergência `dependencia: regra-negocio:saque-exige-kyc` e `suspeitoPor` com a causa `revalidado alterado`, o resultado da revalidação os lista em `suspeitasPropagadas`, e o histórico do serviço não muda

#### Scenario: Relação genérica não propaga para o nó vizinho
- **WHEN** um nó é revalidado como `alterado` e só se liga a outro por `relacionado-a`
- **THEN** a aresta fica `suspeito`, mas o nó vizinho mantém o status

#### Scenario: Profundidade limitada
- **WHEN** C `depende-de` B, B `depende-de` A, A muda de fonte e `profundidadePropagacao` vale 1
- **THEN** B fica `suspeito` por propagação e C não é alterado

#### Scenario: Configuração inválida
- **WHEN** `ciclo.propagacao` cita um tipo de relação fora do vocabulário
- **THEN** `kg validar` falha e indica o tipo desconhecido

### Requirement: Retirada da suspeita propagada
A retirada só desfaz alarme falso. Quando o item de origem é revalidado como `inalterado`, o sistema SHALL remover a divergência `dependencia: <origem>` dos itens que ele marcou com a causa `fonte alterada`. Suspeitas de causa `revalidado alterado`, `revalidado invalido` ou `conteúdo atualizado` (a origem mudou de fato) MUST NOT ser retiradas pela origem: só saem quando o próprio dependente é revalidado. Se a origem marcada por fonte alterada é depois revalidada como `alterado`, a causa passa a não retirável. O item cuja única divergência era a retirada MUST voltar ao status que tinha antes da propagação (`ativo` ou `vencido`, conforme o prazo; um item que já estava `suspeito` sem divergência continua `suspeito`). Itens revalidados depois da propagação MUST NOT ser alterados. A retirada MUST NOT escrever no histórico.

#### Scenario: Alarme falso
- **WHEN** um arquivo de `enginex-wallet` muda só em comentários, `servico:enginex-wallet` fica suspeito por fonte e seus dependentes por propagação, e o agente revalida o serviço como `inalterado`
- **THEN** os dependentes voltam ao status anterior, sem entrada nova de revalidação no histórico deles

#### Scenario: Origem alterada e depois confirmada inalterada não retira
- **WHEN** `servico:enginex-wallet` é revalidado como `alterado`, o gateway que o chama fica suspeito, e numa revisão periódica posterior o wallet é revalidado como `inalterado`
- **THEN** o gateway continua `suspeito` com `dependencia: servico:enginex-wallet` até ser revalidado

#### Scenario: Duas origens
- **WHEN** um dependente está suspeito por duas origens com fonte alterada e uma delas é confirmada `inalterado`
- **THEN** ele continua `suspeito` só com a divergência da outra origem

#### Scenario: Dependente com outra divergência
- **WHEN** um dependente tinha também uma fonte própria alterada
- **THEN** ele continua `suspeito` com a divergência da fonte própria
