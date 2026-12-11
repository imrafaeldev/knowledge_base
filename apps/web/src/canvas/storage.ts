// Preferências do leitor de canvases no navegador (mesmas chaves do viewer: `kg-canvas:<chave>`), só leitura de dados
// do servidor: aqui ficam apenas escolhas da pessoa (tema por canvas, marcações de checklist, seções lidas…).

export function prefRead<T>(key: string, fallback: T): T {
  try {
    const v = localStorage.getItem(`kg-canvas:${key}`);
    return v == null ? fallback : (JSON.parse(v) as T);
  } catch {
    return fallback;
  }
}

export function prefWrite(key: string, value: unknown) {
  try {
    localStorage.setItem(`kg-canvas:${key}`, JSON.stringify(value));
  } catch {
    /* sem armazenamento: vale só nesta sessão */
  }
}

/** Progresso de leitura de um canvas: seções lidas e a última aberta. */
export interface ReadingProgress {
  lidas: string[];
  ultima: string | null;
  em?: string;
}

export const readingProgress = (id: string) => prefRead<ReadingProgress>(`leitura:${id}`, { lidas: [], ultima: null });

export function saveProgress(id: string, change: (p: ReadingProgress) => void): ReadingProgress {
  const p = readingProgress(id);
  change(p);
  p.em = new Date().toISOString();
  prefWrite(`leitura:${id}`, p);
  return p;
}

/** Movimento reduzido: preferência do leitor ou a do sistema. */
export function reducedMotion(): boolean {
  const pref = prefRead<boolean | null>("movimento-reduzido", null);
  if (pref != null) return pref;
  return typeof matchMedia === "function" && matchMedia("(prefers-reduced-motion: reduce)").matches;
}
