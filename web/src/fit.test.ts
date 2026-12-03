import assert from 'node:assert/strict'
import { test } from 'node:test'
import { bestContext, enough, fit, type Hardware, suggest } from './fit.ts'

const pc = (vram: number, ram: number, maker = vram ? 'nvidia' : ''): Hardware => ({ cpu: '', gpu: '', maker, ram, vram, disk: 500 })
const names = (h: Hardware) => suggest(h).map((s) => `${s.size}: ${s.ollama}`)

test('suggestions follow the computer', () => {
  assert.deepEqual(names(pc(8, 31)), ['Leggero: qwen3.5:4b', 'Equilibrato: qwen3.5:9b', 'Più capace: qwen3.6:35b'])
  assert.deepEqual(names(pc(0, 8)).slice(0, 1), ['Leggero: qwen3.5:4b'])
  assert.equal(names(pc(24, 128)).at(-1), 'Più capace: ornith-1.5:122b')
  assert.deepEqual(suggest(pc(0, 4)), [])
  for (const h of [pc(0, 16), pc(6, 16), pc(12, 32), pc(16, 64), pc(13, 18, 'apple')]) {
    const found = suggest(h)
    assert.ok(found.length > 0 && found.every((s) => fit(h, s.ollama, s.bytes, 16384) !== 'big'))
  }
})

test('context says what it covers and costs', () => {
  assert.equal(enough(16384, 16384), 'yes')
  assert.equal(enough(16384, 32768), 'tight')
  assert.equal(enough(8192, 65536), 'no')
  // the memory of the graphics card ends before the model does
  assert.equal(fit(pc(8, 32), 'llama3.1:8b', 4.9e9, 8192), 'fast')
  assert.equal(fit(pc(8, 32), 'llama3.1:8b', 4.9e9, 65536), 'slow')
  assert.equal(bestContext(pc(8, 32), 'llama3.1:8b', 4.9e9), 16384)
  assert.equal(bestContext(pc(8, 32), 'x', 1e9, 4096), 8192)
})
