import assert from 'node:assert/strict'
import { test } from 'node:test'
import { describeCron, parseCron, toCron } from './schedule.ts'

test('schedules are read, written and described', () => {
  for (const [cron, text] of [
    ['0 * * * *', 'Ogni ora'],
    ['5 * * * *', 'Ogni ora, al minuto 5'],
    ['30 8 * * *', 'Ogni giorno alle 08:30'],
    ['0 9 * * 1-5', 'Dal lunedì al venerdì alle 09:00'],
    ['0 18 * * 0,1,4', 'Ogni lunedì, giovedì e domenica alle 18:00'],
    ['0 9 L * *', 'L’ultimo giorno di ogni mese alle 09:00'],
    ['*/10 * * * *', 'Pianificazione */10 * * * *'],
  ]) {
    assert.equal(describeCron(cron), text)
    assert.equal(toCron(parseCron(cron)), cron)
  }
  const now = new Date(2026, 11, 3, 12)
  assert.equal(parseCron('30 9 4 12 *', true, now).on, '2026-12-04')
  assert.equal(parseCron('30 9 2 1 *', true, now).on, '2027-01-02')
  assert.equal(toCron(parseCron('30 9 4 12 *', true, now)), '30 9 4 12 *')
})
