## Context

`modelo.ligar` grava arestas com id `<origem>|<tipo>|<destino>`. Não há sugestão nem forma de trocar o tipo sem remover a aresta e perder o ciclo. O projeto é Python sem dependências; a sugestão precisa ser barata e determinística.

## Goals / Non-Goals

**Goals:** sugerir bem nos casos comuns (serviço↔tabela/evento/endpoint/regra/decisão); permitir correção sem perder histórico.

**Non-Goals:** reclassificar o grafo em lote automaticamente; usar modelo de linguagem.

## Decisions

1. **Três sinais com pesos fixos.** `confianca = 0.5·tabela + 0.35·verbo + 0.15·frequência`, cada sinal normalizado em [0,1]. Tabela de pares de tipos de nó e léxico de verbos (PT e EN, radicalizados com o mesmo `busca.radical`) ficam em `relacoes.py`. A frequência vem das arestas não genéricas do próprio grafo para o par `(tipoOrigem, tipoDestino)`. Alternativa (só verbos): falha quando a descrição é vaga.
2. **Direção conta.** O léxico distingue "publica" (origem publica destino) de "é publicado por"; se o verbo indica sentido inverso, a sugestão diz `inverter: true` em vez de propor um tipo errado.
3. **Retipar é uma operação própria**, não um parâmetro de `ligar`, porque muda o id. Implementada dentro da mesma `transacao`, removendo a antiga e inserindo a nova com o `ciclo` copiado.
4. **Limiar 0.6** para aviso e anotação na leitura; abaixo disso a sugestão só aparece em `sugestoesTipo`, para não gerar ruído.
5. **Canvases** que citam o id antigo da aresta (raro: canvases citam nós) são verificados por `kg validar`; não há reescrita automática.

## Risks / Trade-offs

- [Sugestão errada aceita por agente apressado] → motivo explícito na resposta e regra na skill: aceitar só se a descrição confirma; retipar é reversível.
- [Léxico incompleto] → testes com as descrições reais do enginex (`tests/apoio`) para calibrar; o léxico é uma tabela simples de estender.
