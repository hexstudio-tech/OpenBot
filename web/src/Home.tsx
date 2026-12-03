import type { ReactNode } from 'react'
import { Actions } from './Actions'
import { Composer } from './Composer'
import { api, type Automation, type Item, type Lists, useData, useDraft, when, whenFull } from './lib'
import { PlanNote } from './Model'
import { type BlockId, usePrefs } from './prefs'
import { Slip } from './Slip'
import { buttonLink, link } from './ui'

export const statusText = { running: 'Al lavoro', waiting: 'Aspetta te', idle: 'Finito', error: 'Interrotto' }

const examples = [
  'Cerca gli eventi di questo fine settimana nella mia città e proponimene tre',
  'Ogni mattina alle 8 riassumi le email non lette',
  'Scrivi un post con la foto allegata e pubblicalo su Instagram',
]

export function TaskList({ items, current }: { items: Item[]; current?: number }) {
  return (
    <ul>
      {items.map((item) => (
        <li key={item.id} className="[contain-intrinsic-size:auto_3.75rem] [content-visibility:auto]">
          <a
            href={`#/incarichi/${item.id}`}
            aria-current={item.id === current ? 'page' : undefined}
            className="block rounded-md px-3 py-2 hover:bg-ink/6 aria-[current]:bg-paper aria-[current]:font-semibold"
          >
            <span className="block truncate">{item.title}</span>
            <span className="flex items-center gap-1.5 text-sm font-normal text-muted">
              {item.status === 'waiting' && <span className="size-2.5 rounded-xs bg-slip ring-1 ring-slip-line" aria-hidden />}
              {item.status === 'running' && <span className="working size-2.5 rounded-full bg-carbon" aria-hidden />}
              <span className={item.status === 'error' ? 'text-danger' : ''}>{statusText[item.status]}</span>
              <span aria-hidden>·</span> {when(item.updated_at)}
            </span>
          </a>
        </li>
      ))}
    </ul>
  )
}

function Next() {
  const { data } = useData<Automation[]>('/api/automations')
  const next = data?.filter((a) => a.enabled && a.next_run).sort((a, b) => a.next_run! - b.next_run!).slice(0, 5) ?? []
  return (
    <section>
      <h2 className="mb-2 text-lg font-bold">Prossime automazioni</h2>
      {data && next.length === 0 && <p className="text-muted">Nessuna in programma. <a href="#/automazioni" className={link}>Creane una</a>.</p>}
      <ul className="divide-y divide-line">
        {next.map((a) => (
          <li key={a.id} className="flex flex-wrap justify-between gap-x-4 py-2">
            <span>{a.title}</span> <span className="text-muted">{whenFull(a.next_run!)}</span>
          </li>
        ))}
      </ul>
    </section>
  )
}

export function Home({ lists }: { lists: Lists }) {
  const [text, setText] = useDraft('bozza')
  const prefs = usePrefs()
  const start = async (text: string, attachments: string[], skill: string) => {
    const { id } = await api<{ id: number }>('POST', '/api/conversations', { text, attachments, skill })
    location.hash = `/incarichi/${id}`
  }
  const first = lists.items.length === 0
  const ideas = prefs.shortcuts.length ? prefs.shortcuts : first ? examples : []
  // the menu already lists them on wide screens, unless it was told not to
  const inMenu = prefs.recent && !prefs.navIcons && prefs.nav !== 'top'
  const blocks: Record<BlockId, ReactNode> = {
    new: (
      <section key="new">
        <h1 className={`mb-3 font-bold ${lists.pending.length ? 'text-lg' : 'text-2xl md:text-3xl'}`}>Che cosa deve fare {prefs.name}?</h1>
        {lists.ready ? (
          <><Composer label="Nuovo incarico" placeholder="Per esempio: rispondi a Marta e proponi giovedì alle 15…" action="Affida l’incarico" text={text} setText={setText} onSend={start} /><PlanNote /></>
        ) : (
          <div className="rounded-lg border border-line bg-paper p-4">
            <p>Prima serve un modello: è il programma che legge le tue richieste e decide come portarle a termine.</p>
            <a href="#/configura" className={`${buttonLink('primary')} mt-3`}>Configura {prefs.name}</a>
          </div>
        )}
      </section>
    ),
    actions: <Actions key="actions" />,
    shortcuts: lists.ready && ideas.length > 0 && (
      <section key="shortcuts">
        <h2 className="mb-1 font-semibold">{prefs.shortcuts.length ? 'Scorciatoie' : 'Per esempio'}</h2>
        <ul>
          {ideas.map((idea) => (
            <li key={idea}>
              <button type="button" onClick={() => setText(idea)} className="min-h-11 text-left text-carbon underline decoration-line underline-offset-4 hover:decoration-carbon">
                {idea}
              </button>
            </li>
          ))}
        </ul>
        {first && (
          <p className="mt-4 text-muted">
            Per email, calendario, file e social <a href="#/account" className={link}>collega prima gli account</a>.
          </p>
        )}
      </section>
    ),
    next: <Next key="next" />,
    recent: !first && (
      <section key="recent" className={inMenu ? 'md:hidden' : ''}>
        <h2 className="mb-2 text-lg font-bold">Incarichi</h2>
        <div className="-mx-3">
          <TaskList items={lists.items} />
        </div>
      </section>
    ),
  }
  return (
    <div className="mx-auto flex w-full max-w-2xl flex-col gap-10 px-4 pt-6 pb-10 md:pt-14">
      {/* what waits for an answer comes before starting something new */}
      {lists.pending.length > 0 && (
        <section>
          <h2 className="mb-3 text-2xl font-bold">{lists.pending.length === 1 ? 'Una richiesta aspetta te' : `${lists.pending.length} richieste aspettano te`}</h2>
          <div className="space-y-6">
            {lists.pending.map((call) => (
              <Slip key={call.id} call={call} withTitle />
            ))}
          </div>
        </section>
      )}
      {prefs.home.filter((b) => b.on).map((b) => blocks[b.id])}
    </div>
  )
}
