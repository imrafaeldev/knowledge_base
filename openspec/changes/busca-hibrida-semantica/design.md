## Context

`busca.py` monta um corpus de documentos (nós e seções de canvas) com campos ponderados, pontua por BM25 e seleciona com filtros; o mesmo motor existe em JS para o visualizador, com fixture de paridade. O projeto é só biblioteca padrão.

## Goals / Non-Goals

**Goals:** recuperar por significado sem quebrar nada; funcionar offline por padrão; deixar plugar um modelo de embeddings local.

**Non-Goals:** busca semântica no visualizador; embutir um modelo; reordenar com modelo de linguagem.

## Decisions

1. **Fusão de ranks recíprocos (RRF, k = 60)** em vez de somar pontuações: BM25 e cosseno têm escalas diferentes; RRF é robusto e sem calibração.
2. **Associações por NPMI** sobre radicais por documento: barato (vocabulário de poucos milhares de radicais), determinístico, captura sinônimos locais do projeto (termos que os agentes usam juntos). Cache em memória, recalculado quando muda a assinatura do corpus.
3. **Contrato do comando**: stdin `{"modelo": ..., "textos": [...]}`, stdout `{"vetores": [[...], ...]}`. Permite qualquer ferramenta local sem o kg conhecer bibliotecas.
4. **Cache em JSONL** `data/<projeto>/.semantica/<modelo>.jsonl` (`hash → vetor`), gitignored: vetores dependem do modelo e da máquina, e não são conhecimento.
5. **Consentimento explícito para rede externa**: o conteúdo do kg pode ter dados internos da empresa; mandar para fora exige escolha consciente.
6. **`auto` como recomendação na skill**, mantendo `lexico` como padrão técnico para não mudar resultados de quem já depende deles.

## Risks / Trade-offs

- [Associações espúrias em corpus pequeno] → limiar 0.3, mínimo de 3 coocorrências e peso da expansão menor que o termo original.
- [Latência do provedor na primeira busca] → vetores calculados em lote e em cache; `kg semantica aquecer` pré-calcula.
