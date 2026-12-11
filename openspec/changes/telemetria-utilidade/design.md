## Context

O servidor MCP é um processo por sessão; a CLI é um processo por chamada. Todas as leituras e escritas passam por `servico.py`. `busca.pendentes` e `busca.saude` já calculam prioridades e relatórios.

## Goals / Non-Goals

**Goals:** sinal de uso barato, privado e local; consumo direto pela manutenção dos agentes.

**Non-Goals:** telemetria remota ou agregada entre máquinas; uso de pessoas no visualizador (o visualizador é estático e só leitura).

## Decisions

1. **Arquivo local agregado** (`{dia: {id: {devolvido, lido, usado}}}` + `avaliacoes` + `lacunas`), gravado com escrita atômica e trava própria. Versioná-lo geraria um commit a cada leitura e conflitos entre máquinas.
2. **"Usado" por sessão:** o processo MCP mantém o conjunto de ids lidos na sessão; uma escrita que referencia um desses ids conta como uso. Na CLI, a sessão vem de `KG_SESSAO` quando presente; sem ela, só `lido` e `devolvido` são contados.
3. **Avaliação não muda o item:** coerente com o kg operado por agentes. A correção é uma revalidação, que exige olhar a fonte; a avaliação é um sinal para o ranking e para a saúde.
4. **Só termos ausentes nas lacunas**, já normalizados pela busca, para não guardar perguntas inteiras com possíveis dados sensíveis.
5. **Reforço desligado por padrão** e fora do visualizador: preserva a paridade Python × JS e evita que o ranking dependa da máquina sem escolha explícita.

## Risks / Trade-offs

- [Efeito "rico fica mais rico" no ranking] → bônus logarítmico, pequeno e opcional.
- [Arquivo cresce] → janela de 180 dias com poda a cada gravação.
