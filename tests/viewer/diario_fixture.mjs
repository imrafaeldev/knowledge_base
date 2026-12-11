// Diário de exemplo para os testes do modo Mudanças: eventos de três operações visíveis no grafo da fixture de exploração
// (agora = 2026-01-10T00:00:00Z), mais um canvas e um nó que já não existem.
const ev = (em, operacao, id, natureza, extra = {}) => ({ em, operacao, id, natureza, por: "ana", sessao: "s-1", ...extra });

export const EVENTOS = {
  "2026-01": [
    ev("2026-01-05T09:00:00Z", "criar", "decisao:usar-kafka", "no", { por: "bia" }),
    ev("2026-01-08T09:00:00Z", "criar", "conceito:fantasma", "no"),
    ev("2026-01-09T10:00:00Z", "criar", "conceito:hub-central", "no", { tarefa: "ie-600" }),
    ev("2026-01-09T12:00:00Z", "remover", "fluxo-antigo", "canvas", { por: "bia" }),
    ev("2026-01-09T15:30:00Z", "atualizar", "endpoint:post-withdraw", "no", { por: "bia", campos: ["resumo", "nivel"] }),
    ev("2026-01-09T22:00:00Z", "revalidar", "evento:wallet-debited", "no", { campos: ["validadoEm"], resultado: "inalterado" }),
    ev("2026-01-09T23:00:00Z", "ligar", "conceito:titulo-longo|relacionado-a|servico:enginex-wallet", "aresta"),
  ],
  "2025-12": [
    ev("2025-12-20T08:00:00Z", "criar", "modulo:folha-00", "no"),
  ],
};
