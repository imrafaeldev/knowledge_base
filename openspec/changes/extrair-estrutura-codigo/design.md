## Context

`semear.py` já cria nós-âncora de serviços a partir de `enginex-projects/` e documentação. `fontes.py` calcula hash por arquivo ou bloco de linhas e relocaliza blocos movidos. O projeto não pode ter dependências externas, o que exclui parsers como tree-sitter.

## Goals / Non-Goals

**Goals:** cobrir os padrões usados de fato nos repositórios Go do enginex; ser seguro de rodar a qualquer momento (idempotente, não destrutivo).

**Non-Goals:** grafo de chamadas entre funções; análise de tipos; linguagens além de Go/SQL nesta mudança (novos extratores entram pelo mesmo contrato).

## Decisions

1. **Regex por linha com contexto mínimo**, não parser. Os padrões de rota (`\.(Get|Post|Put|Delete|Patch|Handle|HandleFunc)\("(/[^"]*)"`), migrations (`CREATE TABLE (IF NOT EXISTS )?([\w.]+)`) e Kafka (constantes `Topic...= "x.y"`, chamadas `NewWriter/NewReader/Subscribe` com literal) cobrem o caso comum; o resto vai para `naoInterpretados` em vez de virar dado errado.
2. **Contrato de extrator:** função `extrair(repo_dir, config) -> [Item(tipo, chave, titulo, resumo, caminho, linhas, relacao)]`. A orquestração faz o merge com o grafo; os extratores não tocam o grafo.
3. **Fonte com linhas do bloco** (a linha da declaração ± contexto de 0), para que `verificar` detecte mudança e relocalize sem reprocessar.
4. **Prefixo de rota de grupo:** o extrator Go acompanha `r.Route("/api", ...)`/`Group("/v1")` por indentação simples; quando não resolver, registra a rota relativa e marca `rotaParcial: true` no resumo.
5. **Propriedade dos nós:** só nós com tag `extraido` são reescritos. Isso dá ao agente o direito de "adotar" um nó extraído (remover a tag e enriquecê-lo) sem a extração desfazer o trabalho.
6. **Execução sob demanda**, não em cada `manutencao`: a extração é mais cara e muda o grafo; o agente a roda quando trabalha num repositório. `kg doutor` informa quando a última extração tem mais de 30 dias (campo `extracao.ultimaExecucao` no relatório de saúde).

## Risks / Trade-offs

- [Falsos positivos de rota em testes] → `ignorar` padrão inclui `*_test.go`, `vendor/`, `mocks/`.
- [Grafo grande demais no visualizador] → nós `extraido` entram com proximidade 0.7 nas arestas e podem ser ocultados pelo filtro de tipo; a tag permite um filtro dedicado.
- [Nomes de tabela iguais em bancos diferentes] → chave inclui o schema SQL quando existir (`tabela:wallet-saldos`).
