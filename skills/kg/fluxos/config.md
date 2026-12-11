# kg:config — modelos e esforços por harness

1. Chame `kg_config_abrir` (CLI: `kg config abrir`). Ele inicia (ou reaproveita) o painel local em 127.0.0.1 e tenta
   abrir o navegador.
2. Mostre ao usuário a URL devolvida. Se `aberto` vier falso, diga que ele precisa abri-la à mão. Se a chamada
   falhar, mostre o diagnóstico: não afirme que o painel abriu.
3. Quem configura é o usuário, no painel: cinco papéis (simples, medio, alto, complexo, orquestrador) por harness.
   Não escolha modelos por ele nem edite os arquivos de agentes à mão.
4. Depois que ele disser que aplicou, confira com `kg_config_mostrar` (CLI: `kg config doutor`) e repita os avisos de
   reinício ou aprovação de hook.

Este harness é `{{harness}}`; o perfil dele não é herdado pelos outros.
