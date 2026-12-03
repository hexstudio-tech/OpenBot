import assert from 'node:assert/strict'
import { test } from 'node:test'
import { pieces, wav } from './speech.ts'

test('answers become something that can be said', () => {
  assert.deepEqual(pieces('## Oggi\n\n- **Marta** alle [15](https://x.it)\n- Dentista\n\n```js\nx()\n```'), ['Oggi.', 'Marta alle 15. Dentista. Qui c’è del codice: lo trovi scritto.'])
  assert.deepEqual(pieces('| A | B |\n|---|---|\n| uno | due |'), ['A , B.', 'uno , due.'])
  const long = pieces('parola '.repeat(400))
  assert.ok(long.every((p) => p.length <= 301) && long.join(' ').split(' ').length === 400)
  assert.deepEqual(pieces('---\n***'), [])
})

test('a recording is a WAV file', () => {
  const view = new DataView(wav(new Float32Array([0, 1, -2]), 16000))
  assert.equal(view.byteLength, 50)
  assert.equal(view.getUint32(24, true), 16000)
  assert.deepEqual([44, 46, 48].map((at) => view.getInt16(at, true)), [0, 32767, -32767])
})
