import { useRef, useState } from 'react'
import type { Action } from './Actions'
import { api, type Automation, DAYS, describeCron, parseCron, type Schedule, toCron, useAction, useData, whenFull } from './lib'
import { Button, Field, input, Page, Problem } from './ui'

type Draft = { id?: number; title: string; prompt: string; action: string; enabled: boolean; schedule: Schedule }

const blank: Draft = { title: '', prompt: '', action: '', enabled: true, schedule: parseCron('0 8 * * *') }

function Form({ draft, setDraft, onCancel, onDone }: { draft: Draft; setDraft: (d: Draft) => void; onCancel: () => void; onDone: () => void }) {
  const { busy, error, run } = useAction()
  const { schedule } = draft
  const { data: actions } = useData<Action[]>('/api/actions', () => false)
  const change = (part: Partial<Schedule>) => setDraft({ ...draft, schedule: { ...schedule, ...part } })
  const save = async () => {
    const body = { title: draft.title, prompt: draft.prompt, action: draft.action, enabled: draft.enabled, cron: toCron(schedule) }
    if (await run(() => (draft.id ? api('PUT', `/api/automations/${draft.id}`, body) : api('POST', '/api/automations', body)))) onDone()
  }
  return (
    <form className="space-y-4" onSubmit={(e) => { e.preventDefault(); void save() }}>
      <h2 className="text-xl font-bold">{draft.id ? 'Modifica automazione' : 'Nuova automazione'}</h2>
      <Field label="Titolo">
        {(p) => <input {...p} required className={input} value={draft.title} onChange={(e) => setDraft({ ...draft, title: e.target.value })} />}
      </Field>
      {(!!actions?.length || draft.action) && (
        <Field label="Comincia da" hint={draft.action ? 'OpenBot legge questi dati senza usare il modello.' : undefined}>
          {(p) => (
            <select {...p} className={input} value={draft.action} onChange={(e) => setDraft({ ...draft, action: e.target.value })}>
              <option value="">Solo le istruzioni</option>
              {draft.action && !actions?.some((a) => a.id === draft.action) && <option value={draft.action}>Account da ricollegare</option>}
              {actions?.map((a) => <option key={a.id} value={a.id}>{a.label}</option>)}
            </select>
          )}
        </Field>
      )}
      <Field label={draft.action ? 'Istruzioni (facoltative)' : 'Istruzioni'} hint={draft.action ? 'Vuote, ricevi i dati così come sono e non spendi token. Altrimenti il modello parte solo se c’è qualcosa di nuovo.' : 'Scrivile come un incarico completo: ogni volta OpenBot parte da zero.'}>
        {(p) => <textarea {...p} required={!draft.action} rows={5} className={input} value={draft.prompt} onChange={(e) => setDraft({ ...draft, prompt: e.target.value })} />}
      </Field>
      <div className="grid gap-4 sm:grid-cols-2">
        <Field label="Frequenza">
          {(p) => (
            <select {...p} className={input} value={schedule.every} onChange={(e) => change({ every: e.target.value as Schedule['every'], cron: toCron(schedule) })}>
              <option value="hour">Ogni ora</option>
              <option value="day">Ogni giorno</option>
              <option value="workday">Dal lunedì al venerdì</option>
              <option value="week">Ogni settimana</option>
              <option value="custom">Personalizzata (cron)</option>
            </select>
          )}
        </Field>
        {schedule.every === 'week' && (
          <Field label="Giorno">
            {(p) => (
              <select {...p} className={input} value={schedule.day} onChange={(e) => change({ day: Number(e.target.value) })}>
                {[1, 2, 3, 4, 5, 6, 0].map((d) => <option key={d} value={d}>{DAYS[d]}</option>)}
              </select>
            )}
          </Field>
        )}
        {schedule.every === 'custom' && (
          <Field label="Cron" hint="Minuto, ora, giorno, mese, giorno della settimana">
            {(p) => <input {...p} required spellCheck={false} className={`${input} font-mono`} value={schedule.cron} onChange={(e) => change({ cron: e.target.value })} />}
          </Field>
        )}
        {['day', 'workday', 'week'].includes(schedule.every) && (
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
        <Button type="submit" look="primary" busy={busy}>Salva l’automazione</Button>
        <Button look="quiet" onClick={onCancel}>Annulla</Button>
      </div>
    </form>
  )
}

export function Automations() {
  const { data, error } = useData<Automation[]>('/api/automations')
  const [draft, setDraft] = useState<Draft>(blank)
  const dialog = useRef<HTMLDialogElement>(null)
  const action = useAction()
  const opened = useRef<Draft>(blank)
  const open = (d: Draft) => {
    opened.current = d
    setDraft(d)
    dialog.current?.showModal()
  }
  const close = () => {
    const changed = JSON.stringify(opened.current) !== JSON.stringify(draft)
    if (!changed || confirm('Chiudere senza salvare le modifiche?')) dialog.current?.close()
  }
  return (
    <Page title="Automazioni" intro="Incarichi che partono da soli. Se il computer è spento all’ora prevista, partono una volta alla riaccensione.">
      <Problem>{error || action.error}</Problem>
      {data?.length === 0 && <p>Non ci sono automazioni. Puoi crearne una qui, oppure chiederla a parole in un incarico: «ogni mattina alle 8…».</p>}
      {data && data.length > 0 && (
        <ul className="space-y-3">
          {data.map((a) => (
            <li key={a.id} className="rounded-lg border border-line bg-paper p-4">
              <h2 className="text-lg font-bold wrap-anywhere">{a.title}</h2>
              <p>{describeCron(a.cron)}</p>
              <p className="text-sm text-muted">{a.enabled ? a.next_run && `Prossima: ${whenFull(a.next_run)}` : 'In pausa'}</p>
              <p className="mt-2 line-clamp-3 whitespace-pre-wrap wrap-anywhere text-muted">{a.prompt || 'Senza modello'}</p>
              <div className="mt-3 -ml-4 flex flex-wrap">
                <Button look="quiet" disabled={action.busy} onClick={() => action.run(async () => {
                  const { id } = await api<{ id: number }>('POST', `/api/automations/${a.id}/run`)
                  location.hash = `/incarichi/${id}`
                })}>Avvia ora</Button>
                <Button look="quiet" onClick={() => open({ ...a, enabled: !!a.enabled, schedule: parseCron(a.cron) })}>Modifica</Button>
                <Button look="danger" disabled={action.busy} onClick={() => {
                  if (confirm(`Eliminare l’automazione «${a.title}»? Gli incarichi già svolti restano.`)) void action.run(() => api('DELETE', `/api/automations/${a.id}`))
                }}>Elimina</Button>
              </div>
            </li>
          ))}
        </ul>
      )}
      <Button look="primary" className="self-start" onClick={() => open(blank)}>Crea un’automazione</Button>
      <dialog
        ref={dialog}
        aria-label="Automazione"
        onCancel={(e) => {
          e.preventDefault()
          close()
        }}
        className="mx-auto mt-auto mb-0 max-h-[92dvh] w-full max-w-none overscroll-contain rounded-t-xl border border-line bg-desk p-5 pb-[max(1.25rem,env(safe-area-inset-bottom))] text-ink backdrop:bg-black/50 sm:my-auto sm:max-w-lg sm:rounded-xl"
      >
        <Form draft={draft} setDraft={setDraft} onCancel={close} onDone={() => dialog.current?.close()} />
      </dialog>
    </Page>
  )
}
