import { Composer } from './Composer'
import { api, type Item, type Lists, useDraft, when } from './lib'
import { Slip } from './Slip'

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

export function Home({ lists }: { lists: Lists }) {
  const [text, setText] = useDraft('bozza')
  const start = async (text: string, attachments: string[]) => {
    const { id } = await api<{ id: number }>('POST', '/api/conversations', { text, attachments })
    location.hash = `/incarichi/${id}`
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
      <section>
        <h1 className={`mb-3 font-bold ${lists.pending.length ? 'text-lg' : 'text-2xl md:text-3xl'}`}>Che cosa deve fare OpenBot?</h1>
        {lists.ready ? (
          <Composer label="Nuovo incarico" placeholder="Per esempio: rispondi a Marta e proponi giovedì alle 15…" action="Affida l’incarico" text={text} setText={setText} onSend={start} />
        ) : (
          <div className="rounded-lg border border-line bg-paper p-4">
            <p>Prima serve un modello: è il programma che legge le tue richieste e decide come portarle a termine.</p>
            <a href="#/impostazioni" className="mt-3 inline-flex min-h-11 items-center rounded-md bg-carbon px-4 font-semibold text-on-carbon hover:opacity-90">
              Scegli il modello
            </a>
          </div>
        )}
      </section>
      {lists.items.length > 0 ? (
        <section className="md:hidden">
          <h2 className="mb-2 text-lg font-bold">Incarichi</h2>
          <div className="-mx-3">
            <TaskList items={lists.items} />
          </div>
        </section>
      ) : (
        lists.ready && (
          <section>
            <h2 className="mb-1 font-semibold">Per esempio</h2>
            <ul>
              {examples.map((example) => (
                <li key={example}>
                  <button type="button" onClick={() => setText(example)} className="min-h-11 text-left text-carbon underline decoration-line underline-offset-4 hover:decoration-carbon">
                    {example}
                  </button>
                </li>
              ))}
            </ul>
            <p className="mt-4 text-muted">
              Per email, calendario, YouTube e Instagram <a href="#/account" className="text-carbon underline underline-offset-2">collega prima gli account</a>.
            </p>
          </section>
        )
      )}
    </div>
  )
}
