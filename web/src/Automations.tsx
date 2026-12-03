import { useRef, useState } from 'react'
import type { Action } from './Actions'
import { Composer } from './Composer'
import { api, type Automation, useAction, useData, useDraft, whenFull } from './lib'
import { DAYS, describeCron, parseCron, type Schedule, toCron, WEEK } from './schedule'
import { Task } from './Task'
import { Button, Field, input, More, Page, Problem } from './ui'

type Draft = { id?: number; title: string; prompt: string; action: string; enabled: boolean; schedule: Schedule }

const blank: Draft = { title: '', prompt: '', action: '', enabled: true, schedule: parseCron('0 8 * * *') }

function Form({ draft, setDraft, onCancel, onDone }: { draft: Draft; setDraft: (d: Draft) => void; onCancel: () => void; onDone: () => void }) {
  const { busy, error, run } = useAction()
  const { schedule } = draft
  const { data: actions } = useData<Action[]>('/api/actions', () => false)
  const change = (part: Partial<Schedule>) => setDraft({ ...draft, schedule: { ...schedule, ...part } })
  const save = async () => {
    const body = { title: draft.title, prompt: draft.prompt, action: draft.action, enabled: draft.enabled, cron: toCron(schedule), once: schedule.every === 'once' }
    if (await run(() => (draft.id ? api('PUT', `/api/automations/${draft.id}`, body) : api('POST', '/api/automations', body)))) onDone()
  }
  return (
    <form className="space-y-4" onSubmit={(e) => { e.preventDefault(); void save() }}>
      <h2 className="text-xl font-bold">{draft.id ? 'Modifica automazione' : 'Nuova automazione'}</h2>
      <Field label="Titolo">
        {(p) => <input {...p} required className={input} value={draft.title} onChange={(e) => setDraft({ ...draft, title: e.target.value })} />}
      </Field>
      {(!!actions?.length || draft.action) && (
        <Field label="Comincia da" hint={draft.action ? 'RustDot legge questi dati senza usare il modello.' : undefined}>
          {(p) => (
            <select {...p} className={input} value={draft.action} onChange={(e) => setDraft({ ...draft, action: e.target.value })}>
              <option value="">Solo le istruzioni</option>
              {draft.action && !actions?.some((a) => a.id === draft.action) && <option value={draft.action}>Account da ricollegare</option>}
              {actions?.map((a) => <option key={a.id} value={a.id}>{a.label}</option>)}
            </select>
          )}
        </Field>
      )}
      <Field label={draft.action ? 'Istruzioni (facoltative)' : 'Istruzioni'} hint={draft.action ? 'Vuote, ricevi i dati così come sono e non spendi token. Altrimenti il modello parte solo se c’è qualcosa di nuovo.' : 'Scrivile come un incarico completo: ogni volta RustDot parte da zero.'}>
        {(p) => <textarea {...p} required={!draft.action} rows={5} className={input} value={draft.prompt} onChange={(e) => setDraft({ ...draft, prompt: e.target.value })} />}
      </Field>
      <div className="grid gap-4 sm:grid-cols-2">
        <Field label="Frequenza">
          {(p) => (
            <select {...p} className={input} value={schedule.every} onChange={(e) => change({ every: e.target.value as Schedule['every'], cron: toCron(schedule) })}>
              <option value="once">Una volta sola</option>
              <option value="hour">Ogni ora</option>
              <option value="day">Ogni giorno</option>
              <option value="workday">Dal lunedì al venerdì</option>
              <option value="week">In certi giorni della settimana</option>
              <option value="month">Ogni mese</option>
              <option value="custom">Personalizzata (cron)</option>
            </select>
          )}
        </Field>
        {schedule.every === 'once' && (
          <Field label="Giorno">{(p) => <input {...p} type="date" required className={input} value={schedule.on} onChange={(e) => change({ on: e.target.value })} />}</Field>
        )}
        {schedule.every === 'month' && (
          <Field label="Giorno del mese">
            {(p) => (
              <select {...p} className={input} value={schedule.monthDay} onChange={(e) => change({ monthDay: e.target.value })}>
                {Array.from({ length: 28 }, (_, i) => String(i + 1)).map((d) => <option key={d}>{d}</option>)}
                <option value="L">L’ultimo</option>
                {['29', '30', '31'].includes(schedule.monthDay) && <option>{schedule.monthDay}</option>}
              </select>
            )}
          </Field>
        )}
        {schedule.every === 'week' && (
          <fieldset className="sm:col-span-2">
            <legend className="mb-1 font-semibold">Giorni</legend>
            <div className="grid grid-cols-7 gap-1">
              {WEEK.map((d) => (
                <label key={d} className="grid min-h-11 cursor-pointer place-items-center rounded-md border border-muted/70 text-sm has-checked:border-carbon has-checked:bg-carbon has-checked:text-on-carbon has-focus-visible:outline-2 has-focus-visible:outline-offset-2 has-focus-visible:outline-carbon">
                  <input type="checkbox" className="sr-only" aria-label={DAYS[d]} checked={schedule.days.includes(d)} onChange={(e) => change({ days: e.target.checked ? [...schedule.days, d] : schedule.days.filter((x) => x !== d) })} />
                  {DAYS[d].slice(0, 3)}
                </label>
              ))}
            </div>
          </fieldset>
        )}
        {schedule.every === 'custom' && (
          <Field label="Cron" hint="Minuto, ora, giorno, mese, giorno della settimana">
            {(p) => <input {...p} required spellCheck={false} className={`${input} font-mono`} value={schedule.cron} onChange={(e) => change({ cron: e.target.value })} />}
          </Field>
        )}
        {['once', 'day', 'workday', 'week', 'month'].includes(schedule.every) && (
          <Field label="Ora" hint="Nel fuso orario del computer">
            {(p) => <input {...p} type="time" required className={input} value={schedule.at} onChange={(e) => change({ at: e.target.value })} />}
          </Field>
        )}
      </div>
      <label className="flex min-h-11 items-center gap-2">
        <input type="checkbox" className="size-5 accent-carbon" checked={draft.enabled} onChange={(e) => setDraft({ ...draft, enabled: e.target.checked })} />
        Attiva
      </label>
      <Problem>{error}</Problem>
      <div className="flex flex-wrap gap-2">
        <Button type="submit" look="primary" busy={busy} disabled={busy || (schedule.every === 'week' && !schedule.days.length)}>Salva l’automazione</Button>
        <Button look="quiet" onClick={onCancel}>Annulla</Button>
      </div>
    </form>
  )
}

const SKILL = 'Creare un bot o un’automazione'
const examples = [
  'Ogni mattina alle 8 riassumi le email non lette e dimmi a chi devo rispondere',
  'Ogni lunedì cerca le novità su un argomento e mandami solo quelle nuove',
  'Ricordami domani alle 9 di chiamare il dentista',
]

export function Automations({ query }: { query: URLSearchParams }) {
  const { data, error } = useData<Automation[]>('/api/automations')
  const [draft, setDraft] = useState<Draft>(blank)
  const [text, setText] = useDraft('bozza-automazione')
  const dialog = useRef<HTMLDialogElement>(null)
  const action = useAction()
  const opened = useRef<Draft>(blank)
  const chat = Number(query.get('chat')) || 0
  if (chat) return <Task key={chat} id={chat} back="/automazioni" />
  const open = (d: Draft) => {
    opened.current = d
    setDraft(d)
    dialog.current?.showModal()
  }
  const close = () => {
    const changed = JSON.stringify(opened.current) !== JSON.stringify(draft)
    if (!changed || confirm('Chiudere senza salvare le modifiche?')) dialog.current?.close()
  }
  const talk = async (text: string, attachments: string[]) => {
    const { id } = await api<{ id: number }>('POST', '/api/conversations', { text, attachments, skill: SKILL })
    location.hash = `/automazioni?chat=${id}`
  }
  const write = (text: string) => {
    setText(text)
    const area = document.querySelector('textarea')
    area?.scrollIntoView({ block: 'center' })
    area?.focus()
  }
  return (
    <Page title="Automazioni" intro="Incarichi che partono da soli. Se il computer è spento all’ora prevista, partono una volta alla riaccensione.">
      <Problem>{error || action.error}</Problem>
      <section>
        <h2 className="mb-2 text-lg font-bold">Dillo all’assistente</h2>
        <Composer label="Che cosa deve succedere, e quando" placeholder="Scrivi che cosa deve succedere e quando. Insieme precisiamo le istruzioni, poi te la mostro da confermare." action="Parliamone" skills={false} text={text} setText={setText} onSend={talk} />
        {data?.length === 0 && (
          <ul className="mt-2">
            {examples.map((idea) => <li key={idea}><button type="button" onClick={() => write(idea)} className="min-h-11 text-left text-carbon underline decoration-line underline-offset-4 hover:decoration-carbon">{idea}</button></li>)}
          </ul>
        )}
        <Button look="quiet" className="mt-1 -ml-4" onClick={() => open(blank)}>Preferisco compilare il modulo</Button>
      </section>
      {data && data.length > 0 && (
        <section>
          <h2 className="mb-2 text-lg font-bold">In programma</h2>
          <ul className="space-y-3">
            {data.map((a) => (
              <li key={a.id} className="rise rounded-lg border border-line bg-paper p-4">
                <div className="flex items-start justify-between gap-3">
                  <h3 className="min-w-0 text-lg font-bold wrap-anywhere">{a.title}</h3>
                  {!(a.once && !a.enabled && a.last_run) && <label className="-my-2 flex min-h-11 shrink-0 items-center gap-2 text-sm text-muted">
                    {a.enabled ? 'Attiva' : 'In pausa'}
                    <input type="checkbox" role="switch" aria-label={`Attiva ${a.title}`} className="size-6 accent-carbon" checked={!!a.enabled} disabled={action.busy} onChange={(e) => action.run(() => api('PUT', `/api/automations/${a.id}`, { ...a, once: !!a.once, enabled: e.target.checked }))} />
                  </label>}
                </div>
                <p>{describeCron(a.cron, !!a.once)}</p>
                <p className="text-sm text-muted">{a.enabled ? a.next_run && `Prossima: ${whenFull(a.next_run)}` : a.once && a.last_run ? `Fatta: ${whenFull(a.last_run)}` : 'In pausa'}</p>
                <More title="Istruzioni"><p className="whitespace-pre-wrap wrap-anywhere">{a.prompt || 'Nessuna: ricevi i dati così come sono, senza modello.'}</p></More>
                <div className="-mb-2 -ml-4 flex flex-wrap">
                  <Button look="quiet" disabled={action.busy} onClick={() => action.run(async () => {
                    const { id } = await api<{ id: number }>('POST', `/api/automations/${a.id}/run`)
                    location.hash = `/incarichi/${id}`
                  })}>Prova ora</Button>
                  <Button look="quiet" onClick={() => write(`Cambia l’automazione ${a.id}, «${a.title}»: `)}>Cambiala parlando</Button>
                  <Button look="quiet" onClick={() => open({ ...a, enabled: !!a.enabled, schedule: parseCron(a.cron, !!a.once) })}>Modifica</Button>
                  <Button look="danger" disabled={action.busy} onClick={() => {
                    if (confirm(`Eliminare l’automazione «${a.title}»? Gli incarichi già svolti restano.`)) void action.run(() => api('DELETE', `/api/automations/${a.id}`))
                  }}>Elimina</Button>
                </div>
              </li>
            ))}
          </ul>
        </section>
      )}
      <dialog
        ref={dialog}
        aria-label="Automazione"
        onCancel={(e) => {
          e.preventDefault()
          close()
        }}
        className="sheet sm:max-w-lg"
      >
        <Form draft={draft} setDraft={setDraft} onCancel={close} onDone={() => dialog.current?.close()} />
      </dialog>
    </Page>
  )
}
