## Context

`dados.colorir()` atribui a cor por tipo; o status aparece na borda (`render.js`). O estado de exploração já é serializado na URL (`estado.js`) e os temas definem paletas (`palette.js`, `temas.js`). O índice de canvases é carregado para o selo de documento.

## Goals / Non-Goals

**Goals:** leitura imediata da qualidade do grafo para quem consulta; nada de escrita.

**Non-Goals:** lentes para arestas (continuam com o estilo atual); ações de correção (o kg é operado por agentes).

## Decisions

1. **Funções puras de faixa** (`faixa(no, lente, contexto) → {id, rotulo, ordem, risco}`) em `lentes.js`, testáveis sem navegador; `colorir()` passa a delegar a elas.
2. **Escalas por tema:** sequencial para idade e procedência, categórica para tipo e autor, semântica para confiança (ativo/vencido/suspeito/obsoleto já têm cores de status nos temas). Validação de contraste mínimo 3:1 contra o fundo do tema nos testes.
3. **Risco com contorno duplo** reaproveitando o mecanismo de borda; o status continua visível na borda em todas as lentes.
4. **Autor**: usa `origem.atualizadoPor`/`criadoPor` se existir; senão, o `por` da última entrada de `ciclo.historico`; senão, "desconhecido". Assim a lente funciona hoje e melhora quando a autoria for completada.
5. **Filtro de faixa** entra no mesmo mecanismo de filtros combináveis, para herdar contagens e limpeza rápida.

## Risks / Trade-offs

- [Muitas faixas na lente `autor`] → até 7 autores com cor própria (`--dom-1..7`) e o resto em "outros".
- [Desempenho em grafos maiores] → faixas calculadas uma vez por troca de lente ou de dados, não a cada quadro.

## Decisões de implementação

- **Seletor na seção "Visão"** da barra lateral (junto de "Cor dos nós"), e não no cabeçalho: fica acessível no celular e não disputa espaço com a busca. Há também um comando da paleta por lente. Com uma lente de qualidade ativa, o rádio "Cor dos nós" fica oculto e o comando "Alternar cor" indisponível.
- **Tokens em `app.css`/`tema.js`:** `palette.js` é a paleta de comandos; as escalas por tema são os tokens `--lente-1..5` (1–4 em escala, 5 é a cor extra de "ativo sem revisão" e "autor desconhecido"). O teste de `test_tema.mjs` exige contraste mínimo de 3:1 com o fundo e distinção entre todas as cores de cada lente, já misturadas como no preenchimento do nó (42% sobre `--sup-2`). Para isso, `--dom-5` da forja e `--dom-3` da maresia (quase iguais a outro domínio) foram ajustados.
- **Cobertura:** a cor é a da lacuna mais grave (ilhado, sem domínio, sem canvas, sem apelidos), uma por nó; a legenda conta e o clique filtra por lacuna (um nó pode estar em várias). Risco só para ilhado e sem domínio: sem apelidos e sem canvas são quase universais.
- **Contagens facetadas** (nós que passam nos demais filtros, antes do corte do limite), para as demais faixas continuarem informativas com uma faixa filtrada.
- **Risco além da cor:** contorno duplo, marca de exclamação no ícone e, em nó selecionado, trazido à visão ou citado por canvas (que ocupam o contorno), um halo na cor da faixa.
