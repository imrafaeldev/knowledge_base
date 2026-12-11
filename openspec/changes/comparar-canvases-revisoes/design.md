## Context

`canvas.atualizar` lê o anterior e grava o novo sob `trava(raiz)`; o histórico guarda só metadados (`HISTORICO_MAXIMO = 20`). `todos()` lista apenas `canvas/*.json`. O leitor tem histórico e desatualização visíveis, mas sem conteúdo antigo.

## Goals / Non-Goals

**Goals:** permitir que agentes resolvam conflitos com informação; deixar pessoas verem a evolução de uma explicação; comparar documentos irmãos.

**Non-Goals:** restaurar uma revisão antiga por comando (um agente pode reenviar o conteúdo de um instantâneo como patch); diff de diagramas no nível de nós do diagrama (o diagrama inteiro conta como bloco alterado, com os campos alterados).

## Decisions

1. **Instantâneo completo por revisão**, não patch reverso: simples, robusto a mudanças da DSL e barato (canvases têm dezenas de KB). Versionado no git, para que a comparação funcione em qualquer máquina.
2. **10 instantâneos**: cobre o horizonte em que conflitos e revisões recentes importam, sem multiplicar o tamanho do diretório por 20.
3. **Diff por `id`**: a DSL já exige ids únicos de bloco e seção; o diff é determinístico e não depende de heurística de similaridade. Diff de palavras por LCS simples (`difflib.SequenceMatcher` da biblioteca padrão) no Python; no leitor, a mesma rota devolve o diff pronto, sem reimplementar em JS.
4. **Servidor calcula o diff** (`/canvas/<id>/diff.json?de=&para=`), e o leitor só exibe. Alinhamento lado a lado é feito no leitor (só junta seções por id/título).
5. **Conflito com diff resumido**: só ids e autores, não o conteúdo, para manter a resposta pequena; o agente pede o diff completo se precisar.

## Risks / Trade-offs

- [Repositório cresce] → 10 instantâneos × 29 canvases × ~30 KB ≈ 9 MB no pior caso; aceitável e limitado.
- [Instantâneos fora de sincronia após edição manual de arquivo] → o diff usa o que existe; `kg validar` avisa instantâneo com revisão maior que a atual.
