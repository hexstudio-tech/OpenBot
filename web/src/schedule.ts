export const DAYS = ['domenica', 'lunedì', 'martedì', 'mercoledì', 'giovedì', 'venerdì', 'sabato']
/** Monday first, as people read a week. */
export const WEEK = [1, 2, 3, 4, 5, 6, 0]

/** The schedules the form can express. Anything else stays a cron text. */
export type Schedule = {
  every: 'once' | 'hour' | 'day' | 'workday' | 'week' | 'month' | 'custom'
  at: string
  days: number[]
  /** Day of the month, or L for the last one. */
  monthDay: string
  /** Date of something that happens once. */
  on: string
  cron: string
}

const two = (n: string | number) => String(n).padStart(2, '0')
const day = (d: Date) => `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())}`

export function parseCron(cron: string, once = false, now = new Date()): Schedule {
  const tomorrow = new Date(now.getFullYear(), now.getMonth(), now.getDate() + 1)
  const base: Schedule = { every: 'custom', at: '08:00', days: [1], monthDay: '1', on: day(tomorrow), cron }
  const [minute, hour, date, month, week] = cron.trim().split(/\s+/)
  const plain = (text: string, max: number) => /^\d{1,2}$/.test(text ?? '') && Number(text) <= max
  if (plain(minute, 59) && `${hour} ${date} ${month} ${week}` === '* * * *') return { ...base, every: 'hour', at: `00:${two(minute)}` }
  if (!plain(minute, 59) || !plain(hour, 23) || week === undefined) return base
  const at = `${two(hour)}:${two(minute)}`
  if (once && plain(date, 31) && plain(month, 12)) {
    const passed = new Date(now.getFullYear(), Number(month) - 1, Number(date), Number(hour), Number(minute)) < now
    return { ...base, every: 'once', at, on: `${now.getFullYear() + (passed ? 1 : 0)}-${two(month)}-${two(date)}` }
  }
  if (month !== '*') return base
  if (/^(L|\d{1,2})$/.test(date) && week === '*') return { ...base, every: 'month', at, monthDay: date }
  if (date !== '*') return base
  if (week === '*') return { ...base, every: 'day', at }
  if (week === '1-5') return { ...base, every: 'workday', at }
  if (/^[0-7](,[0-7])*$/.test(week)) return { ...base, every: 'week', at, days: [...new Set(week.split(',').map((d) => Number(d) % 7))] }
  return base
}

export function toCron({ every, at, days, monthDay, on, cron }: Schedule) {
  if (every === 'custom') return cron.trim()
  const [hour, minute] = at.split(':').map(Number)
  if (every === 'hour') return `${minute} * * * *`
  if (every === 'once') return `${minute} ${hour} ${Number(on.slice(8))} ${Number(on.slice(5, 7))} *`
  if (every === 'month') return `${minute} ${hour} ${monthDay} * *`
  return `${minute} ${hour} * * ${every === 'day' ? '*' : every === 'workday' ? '1-5' : [...days].sort().join(',')}`
}

export function describeCron(cron: string, once = false) {
  const { every, at, days, monthDay, on } = parseCron(cron, once)
  if (every === 'once') return `Una volta, il ${new Date(`${on}T00:00`).toLocaleDateString('it-IT', { day: 'numeric', month: 'long' })} alle ${at}`
  if (every === 'hour') return at === '00:00' ? 'Ogni ora' : `Ogni ora, al minuto ${Number(at.slice(3))}`
  if (every === 'day') return `Ogni giorno alle ${at}`
  if (every === 'workday') return `Dal lunedì al venerdì alle ${at}`
  if (every === 'week') return `Ogni ${new Intl.ListFormat('it').format(WEEK.filter((d) => days.includes(d)).map((d) => DAYS[d]))} alle ${at}`
  if (every === 'month') return `${monthDay === 'L' ? 'L’ultimo giorno' : `Il giorno ${monthDay}`} di ogni mese alle ${at}`
  return `Pianificazione ${cron}`
}
