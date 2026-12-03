import { CalendarDays, FolderOpen, Images, type LucideIcon, Mail, MailOpen, MessageSquare, SquarePlay } from 'lucide-react'
import { api, type Call, useAction, useData } from './lib'
import { Button, Problem, Spinner } from './ui'

export type Action = { id: string; label: string; group: string }
const icons: Record<string, LucideIcon> = { Gmail: Mail, Calendar: CalendarDays, YouTube: SquarePlay, Instagram: Images, Gokapi: FolderOpen }

/** What needs no model: one press, and the account is read. */
export function Actions() {
  const { data } = useData<Action[]>('/api/actions')
  const { busy, error, run } = useAction()
  if (!data?.length) return null
  return (
    <section aria-label="Azioni pronte">
      <h2 className="font-semibold">Guarda subito</h2>
      <p className="mb-2 text-sm text-muted">Senza modello e senza token.</p>
      <ul className="grid grid-cols-2 gap-2 sm:grid-cols-3">
        {data.map((a) => {
          const Icon = icons[a.group] ?? MessageSquare
          return (
            <li key={a.id}>
              <Button className="size-full justify-start text-left" disabled={busy} onClick={() => run(async () => {
                location.hash = `/incarichi/${(await api<{ id: number }>('POST', `/api/actions/${a.id}`)).id}`
              })}>
                <Icon className="size-5 shrink-0 text-carbon" aria-hidden />
                <span className="min-w-0 wrap-anywhere">{a.label}</span>
              </Button>
            </li>
          )
        })}
      </ul>
      <Problem>{error}</Problem>
    </section>
  )
}

type Mail = { id: string; from: string; subject: string; date: string; text: string; unread: boolean }

/** The list that the assistant reads, as rows. */
function mails(result: string): Mail[] {
  return result.split(/\n\n(?=id )/).flatMap((block) => {
    const match = /^id (\S+)( \(non letta\))?\nDa: (.*)\nOggetto: (.*)\nData: (.*)(?:\n([\s\S]*))?$/.exec(block)
    if (!match) return []
    const [, id, unread, from, subject, date, text = ''] = match
    return [{ id, unread: !!unread, from: from.replace(/\s*<[^>]*>$/, '').replace(/^"|"$/g, '') || from, subject, date, text }]
  })
}

/** The result of a button, which is the answer itself. `ask` writes to the assistant. */
export function Result({ call, idle, ask, write }: { call: Call; idle: boolean; ask: (text: string) => Promise<unknown>; write: (text: string) => void }) {
  const { busy, error, run } = useAction()
  const account = call.args.account ? { account: call.args.account } : {}
  const press = (name: string, args: object) => run(() => api('POST', `/api/conversations/${call.conversation_id}/press`, { name, args: { ...args, ...account } }))
  const off = busy || !idle
  if (call.status === 'running' || call.status === 'approved') return <p className="flex items-center gap-2 text-muted"><Spinner /> {call.label}…</p>
  if (call.status !== 'done') return <Problem>Non riuscito: {call.result}</Problem>
  const result = call.result ?? ''
  const list = call.name === 'gmail_search' ? mails(result) : []
  const archive = (ids: string[], action: string) => press('gmail_organize', { ids, action })

  return (
    <div className="space-y-3">
      {!!call.args.account && <p className="text-sm text-muted" translate="no">{String(call.args.account)}</p>}
      {list.length > 0 ? (
        <>
          <ul className="divide-y divide-line rounded-lg border border-line bg-paper">
            {list.map((m) => (
              <li key={m.id}>
                <button type="button" disabled={off} onClick={() => press('gmail_read', { id: m.id })} className="block w-full px-4 py-3 text-left hover:bg-ink/6 disabled:opacity-70">
                  <span className="flex justify-between gap-3 text-sm text-muted"><span className="truncate">{m.from}</span><span className="shrink-0 tabular-nums">{m.date.slice(0, 5)}</span></span>
                  <span className={`block wrap-anywhere ${m.unread ? 'font-semibold' : ''}`}>{m.subject || '(senza oggetto)'}</span>
                  <span className="line-clamp-2 text-sm text-muted">{m.text}</span>
                </button>
              </li>
            ))}
          </ul>
          <div className="flex flex-wrap gap-2">
            <Button disabled={off} onClick={() => run(() => ask('Riassumi queste email in poche righe, cominciando da quelle che aspettano una mia risposta.'))}>Riassumi</Button>
            {list.some((m) => m.unread) && <Button disabled={off} onClick={() => archive(list.filter((m) => m.unread).map((m) => m.id), 'mark_read')}>Segna tutte come lette</Button>}
          </div>
        </>
      ) : call.name === 'gmail_read' ? (
        <>
          <div className="rounded-lg border border-line bg-paper p-4 whitespace-pre-wrap wrap-anywhere">{result}</div>
          <div className="flex flex-wrap gap-2">
            <Button disabled={off} onClick={() => write('Rispondi a questa email: ')}>Rispondi</Button>
            <Button disabled={off} onClick={() => archive([String(call.args.id)], 'archive')}>Archivia</Button>
            <Button disabled={off} onClick={() => archive([String(call.args.id)], 'mark_read')}><MailOpen className="size-4" aria-hidden />Segna come letta</Button>
          </div>
        </>
      ) : call.name === 'gmail_organize' ? (
        <p className="text-done">{result}</p>
      ) : (
        // identifiers are for the assistant
        <div className="rounded-lg border border-line bg-paper p-4 whitespace-pre-wrap wrap-anywhere">{result.replace(/^id \S+( \(video [^)]*\))?:? ?\n?/gm, '')}</div>
      )}
      <Problem>{error}</Problem>
    </div>
  )
}
