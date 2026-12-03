/** Sound as the transcription wants it: one channel, 16 bits. */
export function wav(samples: Float32Array, rate: number) {
  const view = new DataView(new ArrayBuffer(44 + samples.length * 2))
  const text = (at: number, s: string) => [...s].forEach((c, i) => view.setUint8(at + i, c.charCodeAt(0)))
  text(0, 'RIFF')
  view.setUint32(4, 36 + samples.length * 2, true)
  text(8, 'WAVEfmt ')
  view.setUint32(16, 16, true)
  view.setUint16(20, 1, true)
  view.setUint16(22, 1, true)
  view.setUint32(24, rate, true)
  view.setUint32(28, rate * 2, true)
  view.setUint16(32, 2, true)
  view.setUint16(34, 16, true)
  text(36, 'data')
  view.setUint32(40, samples.length * 2, true)
  samples.forEach((s, i) => view.setInt16(44 + i * 2, Math.max(-1, Math.min(1, s)) * 0x7fff, true))
  return view.buffer
}

/** What to say of an answer: signs, addresses and code are for the eyes. In pieces, so that the voice starts soon. */
export function pieces(markdown: string) {
  const plain = markdown
    .replace(/```[\s\S]*?(```|$)/g, '\nQui c’è del codice: lo trovi scritto.\n')
    .replace(/!\[[^\]]*\]\([^)]*\)/g, '')
    .replace(/\[([^\]]*)\]\([^)]*\)/g, '$1')
    .replace(/https?:\/\/\S+/g, '')
    .replace(/^\s*\|?[\s:|-]+\|[\s:|-]*$/gm, '')
    .replace(/\|/g, ', ')
    .replace(/^\s*(#{1,6}|>|[-*+]|\d+[.)])\s+/gm, '')
    .replace(/[*_`~]/g, '')
  const sentences = plain
    .split(/\n+|(?<=[.!?…:;])\s+/)
    .map((s) => s.replace(/\s+/g, ' ').replace(/^[\s,]+|[\s,]+$/g, ''))
    .filter((s) => /[\p{L}\p{N}]/u.test(s))
    .map((s) => (/[.!?…:;,]$/.test(s) ? s : `${s}.`))
  const out: string[] = []
  for (const long of sentences) {
    for (const s of long.match(/.{1,300}(?=\s|$)|.{1,300}/g) ?? []) {
      // the first piece is short: it is the one that is waited for
      if (out.length > 1 && out.at(-1)!.length + s.length < 240) out[out.length - 1] += ` ${s.trim()}`
      else out.push(s.trim())
    }
  }
  return out
}
