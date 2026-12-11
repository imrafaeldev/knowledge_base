# Bibliotecas vendorizadas (sem build, sem rede)

| Arquivo | Pacote npm | Versão | Licença | SHA-256 |
|---|---|---|---|---|
| `cytoscape.min.js` | cytoscape | 3.34.4 | MIT | `081591ab735b2b6a3b31a3c60f8f3a3e2fee8c92939e0c7820ad1208571b6cd8` |
| `marked.umd.js` | marked | 18.1.3 | MIT | `c34a221dc89e91833a88822e7717b8a0cf27118f8c9a8779dffb48a6be31f97a` |
| `purify.min.js` | dompurify | 3.4.17 | MPL-2.0 ou Apache-2.0 | `cd37898f9782adf54820c413191b5691803f0f137c799d6edcfd38523b4c2c31` |

Origem: `npm pack <pacote>@<versão>`. `marked.umd.js` é o `lib/marked.umd.js` do pacote (não minificado).
Para atualizar: baixe com `npm pack`, substitua o arquivo e atualize esta tabela.

Os módulos próprios do visualizador (`estado`, `dados`, `exploracao`, `grupos`, `rotulos`, `render`, `painel`, `ui` e `app`) não são vendorizados: ficam em `knowledge/viewer/`, sem build, e `exploracao.js` e `grupos.js` também rodam no Node (testes). Nenhuma biblioteca de runtime foi adicionada pela change `improve-knowledge-graph-exploration`.

## Ícones (change `redesign-knowledge-graph-experience`)

Os ícones de tipo de nó e da interface são paths SVG do [Lucide](https://lucide.dev) (licença ISC, © Lucide Contributors),
copiados para `knowledge/viewer/tema.js` (objeto `ICONES`), sem pacote npm nem arquivo vendorizado. Ícones usados:
`server`, `package`, `file-text`, `atom`, `scale`, `workflow`, `plug`, `zap`, `table`, `milestone`, `search`, `terminal`,
`map`, `crosshair`, `route`, `activity`, `layers`, `plus`, `minus`, `scan`, `rotate-ccw`, `copy`, `arrow-left`,
`arrow-right`, `x`, `command`, `menu`, `panel-right`, `network`, `git-fork`, `clock`, `triangle-alert`, `flame`, `pin`,
`maximize-2`, `circle-help`, `filter` e `eye` (alguns simplificados). Os módulos novos desta change (`tema`, `movimento`,
`fundo`, `comandos`, `palette`, `minimapa`, `toolbar`) também são próprios do visualizador; nenhuma biblioteca de runtime
foi adicionada.
