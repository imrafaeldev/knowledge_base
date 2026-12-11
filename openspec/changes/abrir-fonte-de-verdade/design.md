## Context

`fontes.resolver` transforma uma fonte em caminho absoluto; `fontes.verificar` devolve `ok/movida/alterada/removida/indisponivel/nao-local`; `segredos.py` detecta segredos. O servidor só tem GETs e serve `graph.json`, `schema.json` e canvases; o visualizador e o leitor são estáticos.

## Goals / Non-Goals

**Goals:** conferência de um fato em um clique, sem sair do kg; segurança de leitura (nada além do que já foi citado).

**Non-Goals:** navegação livre pelo repositório; edição; realce de sintaxe completo (só palavras-chave, strings e comentários comuns).

## Decisions

1. **Endereçar por item + índice**, nunca por caminho: o cliente não envia caminho, então não há leitura arbitrária. O servidor resolve a fonte a partir do grafo/canvas atual e aplica `resolver` + checagem de que o caminho resolvido fica dentro do diretório do repositório.
2. **Estado calculado na hora** via `fontes.verificar`, sem gravar nada (o visualizador continua só leitura; gravar o estado é papel da verificação dos agentes).
3. **Máscara de segredos** com o mesmo detector usado na escrita, substituindo o valor por `••••`.
4. **Links:** editor por esquema de URL (`vscode://file/<abs>:<linha>`, `cursor://file/...`, `idea://open?file=...&line=...`); remoto derivado de `git remote get-url origin` normalizado para `https://<host>/<dono>/<repo>/blob/<commit>/<caminho>#L<a>-L<b>` (GitHub) ou `/-/blob/` (GitLab). Calculados no servidor, que tem acesso ao disco.
5. **Componente único de fonte** em JS, usado pelo painel e pelo leitor, para não divergir.

## Risks / Trade-offs

- [Servidor exposto na rede com `--host 0.0.0.0` passaria a servir trechos de código] → a rota só responde quando o servidor escuta em 127.0.0.1, salvo `KG_FONTES_REMOTAS=1`; o README já recomenda `--host 127.0.0.1`.
- [Arquivos grandes] → leitura só das linhas necessárias, com limite de 200 linhas e 64 KB.
