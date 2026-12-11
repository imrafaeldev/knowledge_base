## Context

`ciclo.marcar_suspeito` já existe e é chamado por `busca.verificar_fontes`; `modelo.revalidar_item` já propaga `invalido` para as arestas como `obsoleto` (`arestasObsoletas`). As divergências ficam em `ciclo.divergencias`. Não há noção de "por que" um item ficou suspeito além dessa lista de textos.

## Goals / Non-Goals

**Goals:**
- Propagação determinística, limitada e reversível.
- Zero mudança obrigatória nos dados existentes (configuração opcional).

**Non-Goals:**
- Revalidar automaticamente os dependentes (isso é trabalho do agente na leitura).
- Propagar por `relacionado-a` (67% das arestas do enginex; propagar por elas marcaria metade do grafo a cada mudança).

## Decisions

1. **Divergência estruturada.** As divergências propagadas são gravadas como texto `dependencia: <id>` (formato já usado, `alterada: repo:caminho`) e, em paralelo, em `ciclo.suspeitoPor: [{id, causa, em, por?, sessao?}]`. O campo estruturado permite a retirada exata sem parsear texto e é o registro de quem/qual operação causou a suspeita (`kg sessao` lê dele a operação `suspeitaPropagada`). Alternativa (só texto) descartada: frágil.
1a. **Sem entrada no histórico.** A propagação não escreve em `ciclo.historico`: com `historicoMaximo` = 10, um nó com muitas dependências perderia as revalidações reais, e o gráfico de revisões do painel inflaria. O registro fica em `suspeitoPor` e nas divergências.
1b. **Só alarme falso é retirável.** A causa `fonte alterada` (vinda de `verificar-fontes`) é a única que a origem retira ao se confirmar `inalterado`. Se a origem foi revalidada `alterado`/`invalido` ou teve o conteúdo atualizado, a mudança é real, e um `inalterado` posterior (revisão periódica) não diz nada sobre o dependente: ele só sai da suspeita ao ser revalidado. Uma suspeita de fonte cuja origem depois se confirma `alterado` passa a não retirável.
2. **Status anterior guardado.** Ao propagar, grava-se `ciclo.statusAntesSuspeita`, usado na retirada (um item já `suspeito` sem divergência própria, legado, grava `suspeito` e assim continua). O status de prazo é recalculado (`status_efetivo`), então um item que venceu no meio volta como `vencido`.
3. **Direção por tipo no schema.** `ciclo.propagacao` é um mapa `{tipo: "origem" | "destino" | "ambos"}` indicando qual extremidade fica suspeita quando a outra muda. Padrão embutido em código para projetos sem o campo; `knowledge/schema.json` passa a declarar o padrão explicitamente para documentar.
4. **Arestas sempre.** Toda aresta tocada fica suspeita (a afirmação "A relaciona-se a B" depende dos dois lados), inclusive `relacionado-a`; só a passagem para o nó vizinho é filtrada por tipo.
5. **Um salto por padrão.** Cascatas profundas transformariam qualquer mudança de `commons` em suspeita global. O agente que revalidar o dependente como `alterado` dispara o próximo salto naturalmente.
6. **Canvas calculado na leitura.** `apoioSuspeito` é derivado em `canvas.resumo` a partir do grafo; não toca o arquivo do canvas (evita revisões espúrias e conflitos otimistas).

## Risks / Trade-offs

- [Avalanche em nós muito conectados, como `servico:enginex-commons`] → um salto, filtro por tipo e itens obsoletos ignorados; `kg saude` ganha contagem de suspeitos por propagação para monitorar.
- [Retirada incorreta quando o dependente foi alterado à mão entre propagação e retirada] → a retirada só age sobre itens cujo `validadoEm` é anterior à propagação.

## Migration Plan

Sem migração: campos novos são opcionais e criados sob demanda. Rollback = reverter o código: `_validar_ciclo` só exige os campos obrigatórios e aceita chaves extras, então a versão anterior ignora `suspeitoPor` e `statusAntesSuspeita`.
