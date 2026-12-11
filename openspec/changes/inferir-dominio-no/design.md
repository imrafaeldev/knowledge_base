## Context

O domínio é um campo opcional do nó, validado contra `schema.dominios`; mudar só o domínio não revalida (`mudou_classificacao`). Existe a marcação `sem_dominio` em `atualizar_no`, que hoje só remove o domínio; ela não fica gravada como escolha.

## Goals / Non-Goals

**Goals:** reduzir nós sem domínio sem exigir nada do agente; manter a escolha explícita do agente acima da inferência.

**Non-Goals:** reclassificar nós que já têm domínio; criar domínios novos.

## Decisions

1. **Pontuação por soma ponderada:** repositório 0.45, vizinhos 0.3, tarefa 0.3, texto 0.1; a confiança divide pela soma dos pesos dos sinais *presentes*, para que um repositório sozinho possa chegar a 0.6. Na calibração com o enginex a tarefa (0.15 → 0.3) acertou onde repositório e tarefa divergiam (7 de 7; o repositório, 0 de 7): quem é dono do código não diz sobre que assunto o nó é. Texto vale pouco porque as descrições de domínio são curtas e nunca aplica sozinho.
   - **Conflito repositório x tarefa:** a tarefa só vence com maioria clara (>= 3 nós ponderados, >= 70% num domínio); então o repositório sai da conta. Sem vitória clara não se classifica e os dois viram candidatos.
   - **Vizinhos e tarefa:** vizinhos de domínio inferido valem metade e precisam de 2 vizinhos fortes (3 nós, na tarefa) para valer por inteiro.
2. **Limiar duplo (≥ 0.6 e vantagem ≥ 0.2)** evita aplicar em empate. Valores calibrados com `tests/apoio/validar_dominios.py` sobre os nós do enginex que já têm domínio (validação cruzada: esconder o domínio e conferir a inferência), em três cenários: completo, criação (sem o sinal de vizinhos, que o nó recém-criado ainda não tem) e só repositório.
3. **"Sem domínio" vira estado gravado:** `dominioOrigem: "nenhum"` registra a escolha explícita, para a inferência não desfazê-la depois. O `--sem-dominio` existente passa a gravar isso.
4. **Texto reutiliza o motor de busca** (`busca.radicais`) sobre a descrição dos domínios, sem índice novo.
5. **Inferência no `ligar`** só considera o nó sem domínio; nunca muda o domínio do outro lado.

6. **Lote determinístico e sem bola de neve:** em cada passada todos os nós são avaliados contra o estado do início dela e os resultados são aplicados no fim; nós classificados pela própria execução não contam como vizinhos nem como nós da tarefa. O resultado não depende da ordem dos nós.
7. **Repositórios sem domínio:** `reposSemDominio` no schema lista repositórios deliberadamente sem domínio (o conteúdo se espalha por vários); o aviso do `kg validar` os pula.
8. **Reenviar o mesmo domínio** em `atualizar-no` não muda nada (um `inferido` continua `inferido`); o extraído herda do serviço dono o domínio e o `dominioOrigem`.

## Risks / Trade-offs

- [Inferência errada se espalhar por vizinhança] → só nós com `dominioOrigem: declarado` ou repositório contam como vizinhos "fortes"; vizinhos inferidos valem metade.
- [Mapa de repositórios desatualizado] → `kg doutor`/`kg validar` avisam repositório citado em fontes que não está mapeado.

## Migration Plan

Rodar `kg manutencao --inferir-dominios` uma vez sobre `data/enginex` depois de mapear os repositórios no schema, e commitar o resultado separado do código.
