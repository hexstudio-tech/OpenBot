import { useCallback, useEffect, useRef, useState } from 'react'

export type Call = {
  id: number
  conversation_id: number
  name: string
  label: string
  args: Record<string, unknown>
  preview: string | null
  status: 'queued' | 'pending' | 'approved' | 'running' | 'done' | 'error' | 'denied'
  result: string | null
  title?: string
}
export type Status = 'running' | 'waiting' | 'idle' | 'error'
export type Item = { id: number; title: string; status: Status; error: string | null; automation_id: number | null; updated_at: number }
export type Message = { id: number; role: 'user' | 'assistant'; content: string; attachments: string[]; calls: Call[]; created_at: number; direct: number; model: string | null; input: number | null; output: number | null; cached: number | null }
export type Conversation = Item & { messages: Message[]; live: string; note: string }
export type Lists = { items: Item[]; pending: Call[]; ready: boolean }
export type Automation = { id: number; title: string; prompt: string; cron: string; action: string; enabled: number; next_run: number | null; last_run: number | null }

export async function api<T = unknown>(method: string, path: string, body?: unknown): Promise<T> {
  const raw = body instanceof Blob
  let response: Response
  try {
    response = await fetch(path, {
      method,
      headers: body === undefined || raw ? {} : { 'content-type': 'application/json' },
      body: raw ? body : body === undefined ? undefined : JSON.stringify(body),
    })
  } catch {
    throw new Error('OpenBot non risponde. Controlla che il computer sia acceso e connesso.')
  }
  const data = await response.json().catch(() => null)
  if (response.ok) return data
  if (response.status === 401) location.reload() // the session ended: the app shows the login again
  throw new Error(data?.error ?? `Il server ha risposto ${response.status}`)
}

/** Server events, shared by every component through one WebSocket. */
export type Event =
  | { type: 'changed'; conversation: number | null }
  | { type: 'reload' }
  | { type: 'prefs' }
  | { type: 'pull' }
  | { type: 'delta'; conversation: number; at: number; text: string }

const listeners = new Set<(event: Event) => void>()

export function useEvents(listener: (event: Event) => void) {
  const latest = useRef(listener)
  latest.current = listener
  useEffect(() => {
    const call = (event: Event) => latest.current(event)
    listeners.add(call)
    return () => void listeners.delete(call)
  }, [])
}

/** Keeps the connection open. Returns false while it is lost. */
export function useConnection() {
  const [online, setOnline] = useState(true)
  useEffect(() => {
    let socket: WebSocket
    let timer = 0
    let attempts = 0
    let closed = false
    const connect = () => {
      clearTimeout(timer)
      socket = new WebSocket(`${location.origin.replace('http', 'ws')}/api/ws`)
      socket.onopen = () => {
        attempts = 0
        setOnline(true)
        listeners.forEach((l) => l({ type: 'reload' })) // catch up with what was missed
      }
      socket.onmessage = (message) => {
        const event = JSON.parse(message.data)
        listeners.forEach((l) => l(event))
      }
      socket.onclose = () => {
        if (closed) return
        if (attempts > 0) setOnline(false)
        timer = window.setTimeout(connect, Math.min(15_000, 500 * 2 ** attempts++))
      }
    }
    // phones suspend pages: reconnect as soon as the page is looked at again
    const wake = () => {
      if (document.visibilityState === 'visible' && socket.readyState === WebSocket.CLOSED) connect()
    }
    connect()
    document.addEventListener('visibilitychange', wake)
    return () => {
      closed = true
      clearTimeout(timer)
      socket.close()
      document.removeEventListener('visibilitychange', wake)
    }
  }, [])
  return online
}

/** Data from the server, loaded again when `affects` says that an event concerns it. */
export function useData<T>(path: string, affects: (event: Event) => boolean = (e) => e.type === 'changed' || e.type === 'reload') {
  const [data, setData] = useState<T>()
  const [error, setError] = useState('')
  const latest = useRef(0)
  const reload = useCallback(async () => {
    const request = ++latest.current
    try {
      const value = await api<T>('GET', path)
      if (request !== latest.current) return // a newer answer is on its way
      setData(value)
      setError('')
    } catch (e) {
      if (request === latest.current) setError((e as Error).message)
    }
  }, [path])
  useEffect(() => void reload(), [reload])
  useEvents((event) => {
    if (affects(event)) void reload()
  })
  return { data, setData, error, reload }
}

/** Text that survives leaving the page, until the tab is closed. */
export function useDraft(key: string) {
  const [text, setText] = useState(() => sessionStorage.getItem(key) ?? '')
  const update = (text: string) => {
    setText(text)
    if (text) sessionStorage.setItem(key, text)
    else sessionStorage.removeItem(key)
  }
  return [text, update] as const
}

/** For when the control that had the focus goes away, or the page changes. */
export const focusMain = () => document.querySelector('main')?.focus({ preventScroll: true })

/** Runs an action once at a time, keeping its error. */
export function useAction() {
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const run = async (action: () => Promise<unknown>) => {
    setBusy(true)
    setError('')
    try {
      await action()
      return true
    } catch (e) {
      setError((e as Error).message)
      return false
    } finally {
      setBusy(false)
    }
  }
  return { busy, error, run }
}

export function useHash() {
  const [hash, setHash] = useState(location.hash)
  useEffect(() => {
    const update = () => setHash(location.hash)
    addEventListener('hashchange', update)
    return () => removeEventListener('hashchange', update)
  }, [])
  const [path, query] = hash.replace(/^#/, '').split('?')
  return { path: path || '/', query: new URLSearchParams(query) }
}

export const number = (n: number) => n.toLocaleString('it-IT')

const dayMonth = new Intl.DateTimeFormat('it-IT', { day: 'numeric', month: 'short' })
const time = new Intl.DateTimeFormat('it-IT', { hour: '2-digit', minute: '2-digit' })
const full = new Intl.DateTimeFormat('it-IT', { weekday: 'long', day: 'numeric', month: 'long', hour: '2-digit', minute: '2-digit' })

export function when(seconds: number) {
  const date = new Date(seconds * 1000)
  return date.toDateString() === new Date().toDateString() ? time.format(date) : dayMonth.format(date)
}

export const whenFull = (seconds: number) => full.format(new Date(seconds * 1000))

export const DAYS = ['domenica', 'lunedì', 'martedì', 'mercoledì', 'giovedì', 'venerdì', 'sabato']

/** The schedules the form can express. Anything else stays a cron text. */
export type Schedule = { every: 'hour' | 'day' | 'workday' | 'week' | 'custom'; at: string; day: number; cron: string }

export function parseCron(cron: string): Schedule {
  const base: Schedule = { every: 'custom', at: '08:00', day: 1, cron }
  if (cron === '0 * * * *') return { ...base, every: 'hour' }
  const match = /^(\d{1,2}) (\d{1,2}) \* \* (\*|1-5|[0-6])$/.exec(cron)
  if (!match) return base
  const at = `${match[2].padStart(2, '0')}:${match[1].padStart(2, '0')}`
  if (match[3] === '*') return { ...base, every: 'day', at }
  if (match[3] === '1-5') return { ...base, every: 'workday', at }
  return { ...base, every: 'week', at, day: Number(match[3]) }
}

export function toCron({ every, at, day, cron }: Schedule) {
  if (every === 'custom') return cron.trim()
  if (every === 'hour') return '0 * * * *'
  const [hour, minute] = at.split(':').map(Number)
  return `${minute} ${hour} * * ${every === 'day' ? '*' : every === 'workday' ? '1-5' : day}`
}

export function describeCron(cron: string) {
  const { every, at, day } = parseCron(cron)
  if (every === 'hour') return 'Ogni ora'
  if (every === 'day') return `Ogni giorno alle ${at}`
  if (every === 'workday') return `Dal lunedì al venerdì alle ${at}`
  if (every === 'week') return `Ogni ${DAYS[day]} alle ${at}`
  return `Pianificazione ${cron}`
}
