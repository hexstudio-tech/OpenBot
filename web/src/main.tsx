import { CalendarClock, Inbox, Link2, Settings as Gear } from 'lucide-react'
import { StrictMode, useEffect, useRef, useState } from 'react'
import { createRoot } from 'react-dom/client'
import { Access } from './Access'
import { Accounts } from './Accounts'
import { Automations } from './Automations'
import { Home, TaskList } from './Home'
import './index.css'
import { api, focusMain, type Lists, useConnection, useData, useHash } from './lib'
import { useNotifications } from './Notifications'
import { Settings } from './Settings'
import { Task } from './Task'
import { Button, Problem } from './ui'

const sections = [
  { href: '/', name: 'Incarichi', Icon: Inbox },
  { href: '/automazioni', name: 'Automazioni', Icon: CalendarClock },
  { href: '/account', name: 'Account', Icon: Link2 },
  { href: '/impostazioni', name: 'Impostazioni', Icon: Gear },
]

function Shell() {
  const online = useConnection()
  const { path, query } = useHash()
  const { data: lists, error } = useData<Lists>('/api/conversations')
  const task = Number(/^\/incarichi\/(\d+)$/.exec(path)?.[1]) || undefined
  const waiting = lists?.pending.length ?? 0
  useNotifications(lists?.pending.length)

  const name = task ? lists?.items.find((i) => i.id === task)?.title : sections.find((s) => s.href === path)?.name
  useEffect(() => {
    document.title = `${waiting ? `(${waiting}) ` : ''}${name ?? 'Incarichi'} · OpenBot`
  }, [waiting, name])

  // going back from a task returns to the same point of the list
  const previous = useRef(path)
  const listScroll = useRef(0)
  useEffect(() => {
    if (path !== previous.current) {
      scrollTo(0, path === '/' && previous.current.startsWith('/incarichi') ? listScroll.current : 0)
      focusMain()
      previous.current = path
    }
    if (path !== '/') return
    const note = () => {
      listScroll.current = scrollY
    }
    addEventListener('scroll', note, { passive: true })
    return () => removeEventListener('scroll', note)
  }, [path])

  const page = () => {
    if (task) return <Task key={task} id={task} />
    if (path === '/automazioni') return <Automations />
    if (path === '/account') return <Accounts query={query} />
    if (path === '/impostazioni') return <Settings />
    if (lists) return <Home lists={lists} />
    return <div className="p-6">{error ? <Problem>{error}</Problem> : <p className="text-muted">Carico gli incarichi…</p>}</div>
  }

  return (
    // on phones a task takes the whole screen, with its own way back
    <div className={`md:grid md:grid-cols-[17rem_1fr] md:[--nav:0px] ${task ? '[--nav:0px]' : '[--nav:calc(4rem+env(safe-area-inset-bottom))]'}`}>
      <a href="#contenuto" onClick={(e) => { e.preventDefault(); focusMain() }} className="sr-only z-20 rounded-md bg-ink px-4 py-3 text-desk focus:not-sr-only focus:fixed focus:top-2 focus:left-2">
        Vai al contenuto
      </a>
      <div className={`${task ? 'hidden' : ''} fixed inset-x-0 bottom-0 z-10 border-t border-line bg-desk pb-[env(safe-area-inset-bottom)] md:sticky md:inset-auto md:top-0 md:flex md:h-dvh md:flex-col md:border-t-0 md:border-r md:p-3`}>
        <p className="mb-3 hidden items-center gap-2.5 px-3 pt-2 text-lg font-bold md:flex" translate="no">
          <img src="/icon.svg" alt="" width={28} height={28} className="rounded-md" />
          OpenBot
        </p>
        <nav aria-label="Sezioni">
          <ul className="grid grid-cols-4 md:block">
            {sections.map(({ href, name, Icon }) => (
              <li key={href}>
                <a
                  href={`#${href}`}
                  aria-current={path === href || (href === '/' && task) ? 'page' : undefined}
                  className="relative flex h-16 flex-col items-center justify-center gap-1 text-xs text-muted hover:text-ink aria-[current]:font-semibold aria-[current]:text-ink md:h-11 md:flex-row md:justify-start md:gap-3 md:rounded-md md:px-3 md:text-base md:hover:bg-ink/6"
                >
                  <Icon className="size-5" aria-hidden />
                  {name}
                  {href === '/' && waiting > 0 && (
                    <span className="absolute top-1.5 left-1/2 ml-2 min-w-5 rounded-xs bg-slip px-1 text-center text-xs font-bold text-slip-ink md:static md:ml-auto md:text-sm">
                      {waiting}
                      <span className="sr-only"> da approvare</span>
                    </span>
                  )}
                </a>
              </li>
            ))}
          </ul>
        </nav>
        {lists && lists.items.length > 0 && (
          <div className="mt-4 hidden min-h-0 grow overflow-y-auto overscroll-contain border-t border-line pt-3 md:block">
            <h2 className="px-3 pb-1 text-sm font-semibold text-muted">Recenti</h2>
            <TaskList items={lists.items} current={task} />
          </div>
        )}
      </div>
      <main tabIndex={-1} className="min-w-0 pb-(--nav) outline-none">
        <p role="status" className={online ? 'sr-only' : 'sticky top-0 z-20 bg-ink px-4 py-2 text-center text-desk'}>
          {online ? '' : 'Connessione persa. Riprovo da solo…'}
        </p>
        {page()}
      </main>
    </div>
  )
}

function App() {
  const [state, setState] = useState<{ setup_needed: boolean; authenticated: boolean }>()
  const [error, setError] = useState('')
  const { query } = useHash()
  const load = () => {
    setError('')
    api<typeof state>('GET', '/api/state').then(setState, (e) => setError(e.message))
  }
  useEffect(load, [])
  if (error) {
    return (
      <main className="mx-auto max-w-sm space-y-4 px-4 py-20">
        <Problem>{error}</Problem>
        <Button onClick={load}>Riprova</Button>
      </main>
    )
  }
  if (!state) return null
  return state.authenticated ? <Shell /> : <Access setup={state.setup_needed} code={query.get('code') ?? ''} />
}

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <App />
  </StrictMode>,
)
