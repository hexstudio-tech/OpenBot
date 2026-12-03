/** Which models fit in a computer, and how much context is enough. Estimates: the engine has the last word. */
export type Hardware = { cpu: string; gpu: string; maker: string; ram: number; vram: number; disk: number }
export type Fit = 'fast' | 'split' | 'slow' | 'cpu' | 'big'

const GIB = 2 ** 30
/** A few families remember the conversation in a compact way. */
const compact = /qwen-?3\.[5-9]|qwen3-next|lfm|ornith|granite-?4|nemotron-?3/i
/** Only a part of these models works at each word, so they bear a slow memory better. */
const sparse = /-a\d+(\.\d+)?b|moe|gpt-oss|qwen3\.6:35b|gemma4:26b|lfm2\.5:24b|ornith-1\.5:(35|122)b|deepseek-(v|r)\d|mixtral/i

/** Gigabytes taken by what the model keeps in mind. */
export const contextMemory = (name: string, context: number) => (context * (compact.test(name) ? 45_000 : 130_000)) / GIB
export const needs = (name: string, bytes: number, context: number) => bytes / GIB + contextMemory(name, context) + 0.8
/** What a model can use at most. The system and the other programs want their part. */
export const room = (h: Hardware) => (h.maker === 'apple' ? h.vram : h.vram + h.ram * 0.8)

export function fit(h: Hardware, name: string, bytes: number, context: number): Fit {
  const need = needs(name, bytes, context)
  if (need > room(h)) return 'big'
  if (h.vram < 2) return 'cpu'
  if (need <= h.vram) return 'fast'
  return sparse.test(name) ? 'split' : 'slow'
}

export const fitText: Record<Fit, string> = {
  fast: 'Veloce: sta tutto nella scheda video',
  split: 'Discreto: una parte sta nella RAM, ma questo tipo di modello lo sopporta bene',
  slow: 'Lento: una parte sta nella RAM',
  cpu: 'Lento: lavora solo il processore',
  big: 'Troppo grande per la memoria di questo computer',
}

/** From the smallest. `ollama` is the name in its library, `repo` the same model on Hugging Face. */
export type Suggestion = { ollama: string; repo: string; name: string; bytes: number }
const unsloth = (ollama: string, repo: string, name: string, gb: number): Suggestion => ({ ollama, repo: `unsloth/${repo}-GGUF`, name, bytes: gb * 1e9 })
export const QUANT = 'UD-Q4_K_XL'
export const suggestions = [
  unsloth('qwen3.5:4b', 'Qwen3.5-4B', 'Qwen 3.5 4B', 3.3),
  unsloth('qwen3.5:9b', 'Qwen3.5-9B', 'Qwen 3.5 9B', 6.6),
  unsloth('gemma4:12b', 'gemma-4-12b-it', 'Gemma 4 12B', 7.7),
  unsloth('gpt-oss:20b', 'gpt-oss-20b', 'gpt-oss 20B', 14),
  unsloth('gemma4:26b', 'gemma-4-26B-A4B-it', 'Gemma 4 26B', 17),
  unsloth('qwen3.8:27b', 'Qwen3.8-27B', 'Qwen 3.8 27B', 17.7),
  unsloth('qwen3.6:35b', 'Qwen3.6-35B-A3B', 'Qwen 3.6 35B', 23),
  unsloth('ornith-1.5:122b', 'Ornith-1.5-122B', 'Ornith 1.5 122B', 80),
]

/** Three sizes for this computer, the same model never twice. */
export function suggest(h: Hardware) {
  const all = suggestions.map((s) => ({ ...s, fit: fit(h, s.ollama, s.bytes, 16384) })).filter((s) => s.fit !== 'big')
  const largest = (ok: (s: (typeof all)[number]) => boolean) => all.filter(ok).at(-1)
  const half = (s: Suggestion) => needs(s.ollama, s.bytes, 16384) <= room(h) / 2
  const medium = largest((s) => s.fit === 'fast') ?? largest((s) => s.fit === 'cpu' && half(s))
  const large = largest((s) => s.fit !== 'slow' && (s.fit !== 'cpu' || sparse.test(s.ollama))) ?? all.at(-1)
  const chosen = [['Leggero', all[0]], ['Equilibrato', medium], ['Più capace', large]] as const
  return chosen.flatMap(([size, s], i) => (s && !chosen.slice(0, i).some(([, other]) => other?.ollama === s.ollama) ? [{ ...s, size }] : []))
}

export const contexts = [8192, 16384, 32768, 65536, 131072]
/** What people do, and how much context lets them do it without forgetting pieces. */
export const uses = [
  ['Domande veloci e promemoria', 8192],
  ['Posta, calendario e commenti', 16384],
  ['Ricerche sul web e documenti', 32768],
  ['Lavori lunghi, con molti strumenti', 65536],
] as const
export const enough = (context: number, wanted: number) => (context >= wanted ? 'yes' : context >= wanted / 2 ? 'tight' : 'no')

/** The largest context that does not make the model slower than it already is, up to what most jobs need. */
export function bestContext(h: Hardware, name: string, bytes: number, max = Infinity) {
  const good = contexts.filter((c) => c <= max && c <= 65536 && fit(h, name, bytes, c) === fit(h, name, bytes, 8192))
  return good.at(-1) ?? 8192
}

export const gigabytes = (bytes: number) => `${(bytes / 1e9).toLocaleString('it-IT', { maximumFractionDigits: bytes < 1e10 ? 1 : 0 })} GB`
