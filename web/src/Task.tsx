import { Ban, BookOpenCheck, CalendarCheck, Check, ChevronLeft, ChevronRight, CircleAlert, FileText, Trash2 } from 'lucide-react'
import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { Result } from './Actions'
import { Composer, fileName, isPhoto } from './Composer'
import { Design } from './Design'
import { statusText } from './Home'
import { api, type Call, type Conversation, type Message, number, useAction, useData, useDraft, useEvents } from './lib'
import { PlanNote } from './Model'
import { fieldName, rank, show, Slip } from './Slip'
import { Button, buttonLink, Problem, Prose } from './ui'
import { Listen, useReadAloud, useVoice } from './Voice'

function Step({ call }: { call: Call }) {
  const { status, args } = call
  const key = ['query', 'url', 'title', 'to', 'text', 'caption'].find((k) => args[k])
  const icon = {
    done: <Check className="text-done" />,
    error: <CircleAlert className="text-danger" />,
    denied: <Ban className="text-muted" />,
  }[status as string] ?? <span className="working rounded-full bg-carbon" />
  const word = { done: 'Fatto', error: 'Non riuscito', denied: 'Non eseguito' }[status as string] ?? 'In corso'
  return (
    <details className="group rounded-md border border-line bg-paper/60">
      <summary className="flex min-h-11 list-none items-center gap-2.5 px-3 [&::-webkit-details-marker]:hidden">
        <span className="*:block *:size-4" aria-hidden>{icon}</span>
        <span className="sr-only">{word}:</span>
        <span className="shrink-0 font-semibold">{call.label}</span>
        <span className="min-w-0 grow truncate text-muted">{key && show(key, args[key])}</span>
        <ChevronRight className="size-4 shrink-0 text-muted group-open:rotate-90" aria-hidden />
      </summary>
      <div className="space-y-2 border-t border-line px-3 py-2 text-sm">
        {Object.entries(args).sort(([a], [b]) => rank(a) - rank(b)).map(([name, value]) => (
          <p key={name} className="whitespace-pre-wrap wrap-anywhere">
            <span className="text-muted">{fieldName(name)}:</span> {show(name, value)}
          </p>
        ))}
        {call.result && <pre className="max-h-80 overflow-y-auto font-sans whitespace-pre-wrap wrap-anywhere">{call.result}</pre>}
      </div>
    </details>
  )
}

function Elapsed({ since }: { since: number }) {
  const [seconds, setSeconds] = useState(0)
  useEffect(() => {
    const update = () => setSeconds(Math.max(0, Math.round(Date.now() / 1000 - since)))
    update()
    const timer = setInterval(update, 1000)
    return () => clearInterval(timer)
  }, [since])
  return <span aria-hidden className="tabular-nums">{Math.floor(seconds / 60)}:{String(seconds % 60).padStart(2, '0')}</span>
}

/** What the model cost in this conversation. */
function Spent({ messages }: { messages: Message[] }) {
  const sum = (key: 'input' | 'output' | 'cached') => messages.reduce((n, m) => n + (m[key] ?? 0), 0)
  const [read, written, cached] = [sum('input'), sum('output'), sum('cached')]
  if (!read) return null
  return <p className="text-sm text-muted tabular-nums">{number(read)} token letti{cached > 0 && `, di cui ${number(cached)} dalla memoria`}, {number(written)} scritti</p>
}

/** What is happening now, since a local model can take minutes. */
function doing({ messages, live, note }: Conversation) {
  if (note) return note
  const call = messages.at(-1)?.calls.find((c) => c.status === 'running')
  if (call) return `${call.label}…`
  return live ? 'Scrive la risposta…' : 'Il modello ragiona…'
}

/** A job that is now on the calendar, with the way to find it again. */
function Scheduled({ call }: { call: Call }) {
  return (
    <div className="rise flex flex-wrap items-center gap-x-4 gap-y-2 rounded-lg border border-done bg-paper p-4">
      <CalendarCheck className="size-6 shrink-0 text-done" aria-hidden />
      <div className="min-w-0 grow basis-52">
        <p className="font-bold wrap-anywhere">{call.args.title ? String(call.args.title) : call.label}</p>
        <p className="text-sm text-muted">{call.result}</p>
      </div>
      <a href="#/automazioni" className={buttonLink()}>Vedi le automazioni</a>
    </div>
  )
}

export function Task({ id, back = '/' }: { id: number; back?: string }) {
  const { data, setData, error, reload } = useData<Conversation>(
    `/api/conversations/${id}`,
    (e) => e.type === 'reload' || (e.type === 'changed' && e.conversation === id),
  )
  const [text, setText] = useDraft(`bozza-${id}`)
  const action = useAction()
  const end = useRef<HTMLDivElement>(null)
  const follow = useRef(true)

  useEvents((event) => {
    if (event.type !== 'delta' || event.conversation !== id) return
    setData((c) => {
      if (!c) return c
      if (event.at === 0) return { ...c, live: event.text }
      if (event.at === c.live.length) return { ...c, live: c.live + event.text }
      if (event.at > c.live.length) void reload() // a piece is missing
      return c
    })
  })

  // keep the latest text in view, unless the reader scrolled up
  useEffect(() => {
    const note = () => {
      const page = document.documentElement
      follow.current = page.scrollHeight - page.scrollTop - page.clientHeight < 120
    }
    addEventListener('scroll', note, { passive: true })
    return () => removeEventListener('scroll', note)
  }, [])
  useLayoutEffect(() => {
    if (!follow.current) return
    // a request must be read from its beginning, not from its buttons
    const slip = data?.status === 'waiting' && document.querySelector('.slip')
    if (slip) slip.scrollIntoView({ block: 'start' })
    else end.current?.scrollIntoView({ block: 'end' })
  }, [data])

  const { data: voice } = useVoice()
  useReadAloud(data?.status === 'running', data?.messages.at(-1))

  if (!data) return <div className="p-6">{error ? <Problem>{error}</Problem> : <p className="text-muted">Carico l’incarico…</p>}</div>

  const send = (text: string, attachments: string[] = [], skill = '') => {
    follow.current = true
    return api('POST', `/api/conversations/${id}/messages`, { text, attachments, skill })
  }
  // where to see a plan that has run out
  const usage = /https:\/\/chatgpt\.com\/settings\/usage/.exec(data.error ?? '')?.[0]
  const remove = () => {
    if (!confirm(`Eliminare «${data.title}»? La conversazione e gli allegati non si possono recuperare.`)) return
    void action.run(async () => {
      await api('DELETE', `/api/conversations/${id}`)
      location.hash = back
    })
  }

  return (
    <div className="mx-auto flex min-h-dvh w-full max-w-2xl flex-col px-4">
      <header className="sticky top-(--bar) z-10 -mx-4 flex items-center gap-1 border-b border-line bg-desk px-2 py-2 md:px-4 md:py-3">
        <a href={`#${back}`} aria-label={back === '/' ? 'Torna agli incarichi' : 'Torna alle automazioni'} className={`grid size-11 shrink-0 place-items-center rounded-md text-muted hover:bg-ink/6 hover:text-ink ${back === '/' ? 'md:hidden' : ''}`}>
          <ChevronLeft className="size-6" aria-hidden />
        </a>
        <div className="min-w-0 grow">
          <h1 className="truncate font-bold md:text-lg">{data.title}</h1>
          <p role="status" className="text-sm text-muted">{statusText[data.status]}</p>
        </div>
        <button type="button" aria-label="Elimina l’incarico" title="Elimina l’incarico" onClick={remove} className="grid size-11 shrink-0 place-items-center rounded-md text-muted hover:bg-ink/6 hover:text-danger">
          <Trash2 className="size-5" aria-hidden />
        </button>
      </header>

      <div className="grow space-y-5 pt-5 pb-6">
        {data.messages.map((m) =>
          m.role === 'user' ? (
            <div key={m.id} className="rise ml-auto w-fit max-w-[85%] rounded-lg bg-carbon px-4 py-2.5 text-on-carbon">
              <p className="whitespace-pre-wrap wrap-anywhere">{m.content}</p>
              {m.attachments.map((name, i) => isPhoto(name) ? (
                <img key={name} src={`/media/${name}`} alt={`Foto allegata ${i + 1}`} className="mt-2 h-56 max-w-full rounded-md object-contain" />
              ) : (
                <p key={name} className="mt-2 flex items-center gap-2 wrap-anywhere"><FileText className="size-5 shrink-0" aria-hidden />{fileName(name)}</p>
              ))}
              {m.skills.map((name) => <p key={name} className="mt-2 flex items-center gap-1.5 border-t border-on-carbon/30 pt-1.5 text-sm"><BookOpenCheck className="size-4 shrink-0" aria-hidden /><span className="sr-only">Abilità usata:</span>{name}</p>)}
            </div>
          ) : (
            <div key={m.id} className="space-y-3">
              {m.content && <Prose>{m.content}</Prose>}
              {m.content && m.calls.length === 0 && voice?.speak && <Listen id={String(m.id)} text={m.content} />}
              {m.calls.map((call) => (
                m.direct ? <Result key={call.id} call={call} idle={data.status !== 'running'} ask={send} write={(text) => {
                  setText(text)
                  document.querySelector('textarea')?.focus()
                }} />
                : call.status === 'pending' ? <Slip key={call.id} call={call} />
                : call.name === 'figma_design' && call.status === 'done' ? <Design key={call.id} title={String(call.args.title)} design={call.args.design} />
                : ['create_automation', 'update_automation'].includes(call.name) && call.status === 'done' ? <Scheduled key={call.id} call={call} />
                : <Step key={call.id} call={call} />
              ))}
            </div>
          ),
        )}
        {data.status === 'running' && data.live && <Prose>{data.live}</Prose>}
        {data.status === 'running' && (
          <div className="flex items-center gap-2 text-muted">
            <span className="working size-2.5 rounded-full bg-carbon" aria-hidden />
            <span className="shine">{doing(data)}</span> <Elapsed since={data.updated_at} />
          </div>
        )}
        {data.status === 'error' && (
          <div className="rounded-md border border-danger p-4">
            <p className="wrap-anywhere"><strong>L’incarico si è interrotto.</strong> {data.error}</p>
            <div className="mt-3 flex flex-wrap gap-2">
              {usage && <a href={usage} target="_blank" rel="noreferrer" className={buttonLink('primary')}>Gestisci l’uso</a>}
              {data.messages.length > 0 && <Button busy={action.busy} onClick={() => action.run(() => api('POST', `/api/conversations/${id}/resume`))}>Riprendi l’incarico</Button>}
            </div>
          </div>
        )}
        <Problem>{action.error}</Problem>
        {data.status !== 'running' && <Spent messages={data.messages} />}
      </div>

      <div className="sticky bottom-0 z-10 -mx-4 bg-desk px-4 pt-2 pb-[max(0.75rem,env(safe-area-inset-bottom))] md:pb-6">
        {data.status === 'running' ? (
          <Button className="w-full" busy={action.busy} onClick={() => action.run(() => api('POST', `/api/conversations/${id}/stop`))}>
            Interrompi l’incarico
          </Button>
        ) : (
          <><Composer
            compact
            label="Messaggio"
            placeholder={data.status === 'waiting' ? 'Oppure scrivi cosa cambiare…' : 'Aggiungi una richiesta…'}
            action="Invia messaggio"
            text={text}
            setText={setText}
            onSend={send}
          /><PlanNote /></>
        )}
      </div>
      <div ref={end} />
    </div>
  )
}
