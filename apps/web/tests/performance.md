# Desempenho do cache de leitura

Medição de 12 de dezembro de 2026 com o binário de desenvolvimento.
Cada linha usa uma requisição inicial e 100 repetições HTTP sequenciais
ao servidor em loopback. Os percentis usam os tempos das repetições,
incluindo a leitura do corpo da resposta. Todos os tempos estão em ms.

## PostgreSQL no Neon

Projeto Enginex com 1.208 nós e 1.417 relações. Sessão autenticada e
conexão com channel binding obrigatório. O servidor foi reiniciado com o
arquivo de cache SQLite já populado. Os valores de p95 anteriores foram
medidos consultando a versão do banco remoto a cada requisição.

| Rota | Primeiro acesso | Origem inicial | p50 | p95 | p99 | p95 anterior |
| --- | ---: | --- | ---: | ---: | ---: | ---: |
| graph/page?preview=true | 267,24 | SQLite | 0,61 | 0,80 | 0,95 | 124,32 |
| search?q=tenant&limit=20 | 2.736,85 | Construção do índice | 0,53 | 0,69 | 1,03 | 124,58 |
| schema | 0,78 | SQLite | 0,55 | 0,68 | 0,74 | 132,62 |
| sync/status | 124,27 | Neon | 118,20 | 124,82 | 125,34 | 125,00 |

A rajada de leituras quentes cabe na janela de reutilização da revisão
de 750 ms. Uma leitura depois dessa janela volta a consultar o Neon.
O status de sincronização consulta a origem a cada pedido.

## Escala em SQLite local

Projetos sintéticos em cadeia, com N nós e N − 1 relações. Um título
a cada 30 contém o termo de busca. Cache HTTP em disco desativado,
processo reiniciado para cada tamanho.

| Nós | Rota | Primeiro acesso | p50 | p95 | p99 |
| ---: | --- | ---: | ---: | ---: | ---: |
| 10.000 | graph/page?preview=true | 198,70 | 0,56 | 0,65 | 0,87 |
| 10.000 | search?q=tenant&limit=20 | 1.446,40 | 0,51 | 0,62 | 0,80 |
| 50.000 | graph/page?preview=true | 1.008,20 | 0,57 | 0,72 | 0,79 |
| 50.000 | search?q=tenant&limit=20 | 7.513,19 | 0,56 | 1,05 | 1,16 |
| 100.000 | graph/page?preview=true | 2.119,41 | 0,70 | 0,85 | 1,02 |
| 100.000 | search?q=tenant&limit=20 | 17.548,29 | 1,14 | 1,48 | 1,80 |

O custo de classificar o grafo e construir o índice continua visível
no primeiro acesso. As repetições usam a mesma URL. Consultas variadas,
renderização do grafo, dispositivos móveis e carga concorrente exigem
medições próprias.
