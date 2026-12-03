import { useState } from 'react'
import { fileName, isPhoto } from './Composer'
import { api, type Call, focusMain, useAction } from './lib'
import { describeCron } from './schedule'

// also the order in which the fields appear
const names: Record<string, string> = {
  account: 'Account', action: 'Azione', to: 'A', cc: 'Cc', subject: 'Oggetto', body: 'Testo', text: 'Testo', photo: 'Foto',
  caption: 'Didascalia', name: 'Nome', title: 'Titolo', frequency: 'Frequenza', day: 'Giorno', time: 'Ora', state: 'Stato', cron: 'Quando', prompt: 'Istruzioni', words: 'Parole che la richiamano', start: 'Inizio', end: 'Fine', location: 'Luogo', description: 'Descrizione',
  attendees: 'Invitati', url: 'Indirizzo', query: 'Ricerca', file: 'File', filename: 'Nome del file', days: 'Giorni di validità', downloads: 'Download massimi',
  password: 'Password', design: 'Disegno',
}
const values: Record<string, string> = {
  archive: 'Archivia', mark_read: 'Segna come lette', mark_unread: 'Segna come non lette', star: 'Aggiungi una stella', trash: 'Sposta nel cestino',
}
export const fieldName = (name: string) => names[name] ?? name
export const rank = (name: string) => (Object.keys(names).indexOf(name) + 1 || 99)
const long = new Set(['body', 'text', 'caption', 'prompt', 'description'])

const isDate = /^\d{4}-\d\d-\d\d(T\d\d:\d\d(:\d\d)?)?$/

export function show(name: string, value: unknown) {
  if ((name === 'days' || name === 'downloads') && Number(value) === 0) return 'Senza limite'
  if (name === 'file' && /^[0-9a-f]{32}[-.]/.test(String(value))) return isPhoto(String(value)) ? 'Foto allegata' : fileName(String(value))
  if (name === 'cron') return describeCron(String(value))
  if (Array.isArray(value)) return value.join(', ')
  // the day of the week makes a wrong date stand out
  if (typeof value === 'string' && isDate.test(value)) {
    const options = { weekday: 'long', day: 'numeric', month: 'long', year: 'numeric' } as const
    const date = new Date(value.length === 10 ? `${value}T00:00` : value)
    if (!isNaN(+date)) return date.toLocaleString('it-IT', value.length === 10 ? options : { ...options, hour: '2-digit', minute: '2-digit' })
  }
  if (typeof value === 'object') return JSON.stringify(value, null, 2)
  return values[String(value)] ?? String(value)
}

/** The yellow copy: an action exactly as it will happen, waiting for the owner. */
export function Slip({ call, withTitle }: { call: Call; withTitle?: boolean }) {
  const [draft, setDraft] = useState<Record<string, string>>()
  const [always, setAlways] = useState(false)
  const [signed, setSigned] = useState(false)
  const { busy, error, run } = useAction()
  // identifiers mean nothing to people: the preview says what they point to
  const isId = (name: string) => /(^|_)ids?$/.test(name)
  const fields = Object.entries(call.args)
    .filter(([name, value]) => value !== '' && value != null && !(isId(name) && call.preview))
    .sort(([a], [b]) => rank(a) - rank(b))
  const editable = fields.filter(([name, value]) => typeof value === 'string' && !isId(name) && !['photo', 'file', 'action', 'account', 'frequency', 'state'].includes(name))
  const answer = async (approve: boolean) => {
    setSigned(approve)
    if (await run(() => api('POST', `/api/calls/${call.id}`, { approve, always: approve && always, args: draft ?? {} }))) focusMain()
    else setSigned(false)
  }
  const box = 'block w-full rounded-sm border border-slip-ink bg-white/60 px-3 py-2 text-base'

  return (
    <article className="slip scroll-mt-[calc(var(--bar)+5rem)] text-slip-ink" data-signed={signed || undefined} aria-label={`Da approvare: ${call.label}`}>
      <div className="slip-sheet rounded-t-sm bg-slip p-4 sm:p-5">
        <h3 className="text-xl font-bold">{call.label}</h3>
        {withTitle && (
          <a href={`#/incarichi/${call.conversation_id}`} className="mt-0.5 line-clamp-2 underline underline-offset-2">
            {call.title}
          </a>
        )}
        {call.preview && (
          <p className="mt-3 max-h-48 overflow-y-auto overscroll-contain border-l-2 border-slip-line pl-3 text-sm whitespace-pre-wrap wrap-anywhere" tabIndex={0} role="group" aria-label="A cosa si riferisce">
            {call.preview}
          </p>
        )}
        <dl className="mt-3 divide-y divide-slip-line/50 border-t border-slip-line/50">
          {fields.map(([name, value]) => (
            <div key={name} className="py-2.5 last:pb-1 sm:grid sm:grid-cols-[7rem_1fr] sm:gap-3">
              <dt className="text-sm font-semibold sm:pt-0.5">
                {draft && name in draft ? <label htmlFor={`${call.id}-${name}`}>{fieldName(name)}</label> : fieldName(name)}
              </dt>
              <dd className="min-w-0 whitespace-pre-wrap wrap-anywhere">
                {name === 'photo' ? (
                  <img src={`/media/${value}`} alt="Foto che verrà pubblicata" className="h-72 max-w-full rounded-sm object-contain" />
                ) : draft && name in draft ? (
                  long.has(name) ? (
                    <textarea id={`${call.id}-${name}`} value={draft[name]} onChange={(e) => setDraft({ ...draft, [name]: e.target.value })} className={`${box} field-sizing-content min-h-28 resize-none`} />
                  ) : (
                    <input id={`${call.id}-${name}`} type={String(value).includes('T') && isDate.test(String(value)) ? 'datetime-local' : 'text'} value={draft[name]} onChange={(e) => setDraft({ ...draft, [name]: e.target.value })} className={`${box} min-h-11`} />
                  )
                ) : (
                  show(name, value)
                )}
              </dd>
            </div>
          ))}
        </dl>
      </div>
      <div className="slip-stub rounded-b-sm bg-slip px-4 pb-2 sm:px-5">
        <div className="-mx-1 border-t-2 border-dashed border-slip-line sm:-mx-2" />
        {error && <p role="alert" className="pt-3 font-semibold wrap-anywhere">{error}</p>}
        <div className="flex flex-wrap gap-2 pt-4">
          <button type="button" disabled={busy} onClick={() => answer(true)} className="min-h-12 w-full rounded-sm bg-slip-ink px-5 font-semibold text-slip transition-opacity hover:opacity-90 sm:w-auto">
            {draft ? `${call.label} con le modifiche` : call.label}
          </button>
          {editable.length > 0 && (
            <button
              type="button"
              disabled={busy}
              onClick={() => setDraft(draft ? undefined : Object.fromEntries(editable.map(([name, value]) => [name, String(value)])))}
              className="min-h-12 grow rounded-sm border border-slip-ink px-4 font-semibold hover:bg-slip-ink/8 sm:grow-0"
            >
              {draft ? 'Annulla le modifiche' : 'Modifica'}
            </button>
          )}
          <button type="button" disabled={busy} onClick={() => answer(false)} className="min-h-12 grow rounded-sm border border-slip-ink/0 px-4 font-semibold hover:bg-slip-ink/8 sm:grow-0">
            Rifiuta
          </button>
        </div>
        <label className="mt-1 flex min-h-11 w-fit items-center gap-2.5 text-sm">
          <input type="checkbox" checked={always} onChange={(e) => setAlways(e.target.checked)} className="size-5 shrink-0 accent-slip-ink" />
          Non chiedere più per «{call.label}»
        </label>
      </div>
    </article>
  )
}
