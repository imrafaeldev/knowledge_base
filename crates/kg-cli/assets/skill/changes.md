# Specs e Changes no kg

O grafo guarda **fatos observados**. O que o produto **deve** fazer fica em specs vigentes e Changes, por projeto:

```
data/<projeto>/specs/<capacidade>.toon          vigente (capacidade pode ter níveis: grafo/modelo)
data/<projeto>/changes/<id>/change.toon         contrato da revisão atual (fonte normativa)
data/<projeto>/changes/<id>/canvas.json         apresentação, vinculada à revisão e ao hash
data/<projeto>/changes/<id>/estado.json         progresso, aprovação, evidências e auditoria
data/<projeto>/changes/<id>/historico/<rev>/    o par de cada revisão
```

Não edite esses arquivos à mão: use as ferramentas `kg_spec_*`, `kg_change_*`, `kg_orchestrate_*` (CLI: `kg spec`,
`kg change`, `kg orchestrate`). Os fluxos prontos são `kg:explore`, `kg:propose`, `kg:apply`, `kg:verify`, `kg:archive`
e `kg:config` (textos em `fluxos/`).

## Contrato

```toon
esquema: 1
id: limite-saque
titulo: Limite diário de saque
objetivo: Recusar saques acima do limite diário.
escopo[1]: serviço de saque
naoObjetivos[1]: limite mensal
design: Validar antes do débito.
decisoes[1]{id,titulo,texto}:
  dec1,Validar no serviço,A regra fica no domínio.
deltas[1]:
  - id: d1
    capacidade: saque/limite
    operacao: adicionar
    requisito: limite-diario
    nome: Limite diário
    conteudo:
      enunciado: O sistema DEVE recusar saques acima do limite diário.
      cenarios[1]:
        - id: acima-do-limite
          nome: Acima do limite
          passos[2]: WHEN o saque passa do limite,THEN o saque é recusado
tarefas[1]:
  - id: "1.1"
    titulo: Validar o limite
    escopo[1]: wallet/internal/withdraw
```

Pode ser enviado em JSON com os mesmos campos. Regras:

- `adicionar` exige `nome` e `conteudo`; `modificar` exige o requisito **completo** (cenário que sai vai em
  `cenariosRemovidos`); `remover` exige `motivo`; `renomear` exige `novoNome`. A identidade (`requisito`) nunca muda
  nem é reaproveitada.
- Enunciado com `SHALL`, `MUST`, `DEVE` ou `DEVEM`; todo requisito tem cenário com `WHEN/QUANDO` e `THEN/ENTÃO`.
- A base de cada delta é preenchida pelo kg. Se a vigente andar, só `kg_change_rebase` resolve (`resolutions`: uma decisão por delta).
- Fonte que ainda não existe é aceita numa proposta; ela não torna o requisito um fato verificado.

## Ciclo

`rascunho → proposta → aprovada → em-implementacao → verificada → arquivada` (ou `cancelada`, com histórico).

- Mudar o contrato cria uma revisão e **invalida** aprovação e verificação. Progresso, evidências e nível das tarefas
  são operacionais e não mudam a revisão.
- **Aprovação é humana.** Pergunte ao usuário na própria conversa; só com um sim claro registre `approvedBy` (a
  pessoa) e `confirmation` (a resposta dela). Nas ferramentas que mudam a Change, passe também a `revision` atual. Nomes de agentes são recusados. O mesmo vale para dispensar o ciclo de
  UI, aceitar modelo divergente, exceção de conformidade e cutover.
- Arquivar exige revisão aprovada e verificada, tarefas obrigatórias concluídas, dependências arquivadas e nenhum
  conflito bloqueante. Repetir é seguro; uma interrupção deixa a versão antiga ou a nova, nunca a mistura.

## Canvas da Change

O padrão é gerado junto e cita todos os itens por id em blocos `norma` (o conteúdo vem do contrato na leitura). Para
explicar, publique `narrative` (blocos comuns) com `kg_change_publish_canvas`; narrativa não cria requisito. Revisão
nova deixa o canvas `desatualizada` e a aprovação bloqueada até regenerar.

## Conflitos, impacto e conformidade

- `kg_change_impact` (`depth`): graus `direto`, `transitivo`, `inferido`, `desconhecido`, com caminho e **lacunas**. Nunca
  diga que o impacto está completo.
- `kg_change_conflicts`: estruturais bloqueiam (mesmo requisito, identidade repetida, dependência removida, baseline
  divergente); arquivo, nó ou texto parecido só avisam. Resolva com `kg_change_resolve` (`conflict`, `precedent`, `justification`: quem segue primeiro).
- `kg_change_evidence`: `teste` (comando, ambiente, fonte ou commit), `inspecao` (fontes e justificativa) ou
  `excecao` (aprovação humana; continua "sem prova"). Prefira `kg change evidence ... --run -- <comando>`.
  Fonte que muda desatualiza a evidência.
- `kg_drift`: spec vigente × fontes. Nunca reescreva a spec para combinar com o código.

## Orquestração

Níveis por risco e estrutura (0 a 3 em `risco`, `ambiguidade`, `alcance`, `concorrencia`, `criticidade`,
`testabilidade`): **complexo** se concorrência ≥ 2, criticidade 3 ou risco 3; senão **alto** se alcance, risco ou
criticidade ≥ 2, ou ambiguidade/testabilidade 3; **simples** só sem alcance, concorrência nem criticidade e com risco,
ambiguidade e testabilidade ≤ 1; o resto é **medio**. O orquestrador coordena e não é nível.

`kg_orchestrate_plan` → `kg_orchestrate_dispatch` (`lease` e `package` mínimo) → delegue como `howToDelegate` manda →
`kg_orchestrate_result` com a `effectiveConfig` que o harness informou (ou nada). Sessão caiu: `kg_orchestrate_resume`,
confira o estado real, `kg_orchestrate_reconcile`.
Escalonamento só por complexidade, se a política local permitir, sem rebaixar e sem passar por cima de nível escolhido
pelo usuário.
