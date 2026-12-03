import { Blocks, CalendarClock, Inbox, type LucideIcon, Settings as Gear } from 'lucide-react'
import { StrictMode, useEffect, useRef, useState } from 'react'
import { createRoot } from 'react-dom/client'
import { Access } from './Access'
import { Accounts } from './Accounts'
import { Automations } from './Automations'
import { Home, TaskList } from './Home'
import './index.css'
import { api, focusMain, type Lists, useConnection, useData, useEvents, useHash } from './lib'
import { loadPrefs, type SectionId, usePrefs } from './prefs'
import { useNotifications } from './Notifications'
import { Settings } from './Settings'
import { Setup } from './Setup'
import { Task } from './Task'
import { Button, Problem } from './ui'

const sections: Record<SectionId, { href: string; name: string; Icon: LucideIcon }> = {
  incarichi: { href: '/', name: 'Incarichi', Icon: Inbox },
  automazioni: { href: '/automazioni', name: 'Automazioni', Icon: CalendarClock },
  account: { href: '/account', name: 'Strumenti', Icon: Blocks },
  impostazioni: { href: '/impostazioni', name: 'Impostazioni', Icon: Gear },
}
const settingsPages: Record<string, string> = { modello: 'Modello', assistente: 'Assistente', voce: 'Voce', aspetto: 'Aspetto', disposizione: 'Disposizione', accesso: 'Accesso', notifiche: 'Notifiche', sistema: 'Sistema' }

function Shell() {
  const online = useConnection()
  const { path, query } = useHash()
  const { data: lists, error } = useData<Lists>('/api/conversations')
  const task = Number(/^\/incarichi\/(\d+)$/.exec(path)?.[1]) || undefined
  const waiting = lists?.pending.length ?? 0
  useNotifications(lists?.pending.length)

  const prefs = usePrefs()
  useEffect(() => void loadPrefs().catch(console.warn), []) // the cached ones stay until the next event
  useEvents((event) => {
    if (event.type === 'prefs' || event.type === 'reload') void loadPrefs().catch(console.warn)
  })

  const settingsPage = /^\/impostazioni\/(\w+)$/.exec(path)?.[1] ?? ''
  const setup = path === '/configura'
  const name = task ? lists?.items.find((i) => i.id === task)?.title
    : setup ? 'Configurazione' : settingsPages[settingsPage] ?? Object.values(sections).find((s) => s.href === path)?.name
  useEffect(() => {
    document.title = `${waiting ? `(${waiting}) ` : ''}${name ?? 'Incarichi'} · ${prefs.name}`
  }, [waiting, name, prefs.name])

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
    if (path === '/automazioni') return <Automations query={query} />
    if (path === '/account') return <Accounts query={query} />
    if (path.startsWith('/impostazioni')) return <Settings page={settingsPage} />
    if (setup) return <Setup step={Math.min(4, Math.max(1, Number(query.get('passo')) || 1))} />
    if (lists) return <Home lists={lists} />
    return <div className="p-6">{error ? <Problem>{error}</Problem> : <p className="text-muted">Carico gli incarichi…</p>}</div>
  }

  // a task on a phone, and the first configuration, take the whole screen with their own way back
  const full = task || setup || (path === '/automazioni' && query.has('chat'))
  const top = prefs.nav === 'top'
  const icons = prefs.navIcons && !top
  const below = prefs.navPhone === 'bottom'
  const bar = [
    full ? 'hidden' : '',
    'z-10 border-line bg-desk md:z-20',
    below ? 'fixed inset-x-0 bottom-0 border-t pb-[env(safe-area-inset-bottom)] md:border-t-0 md:pb-0' : 'sticky top-0 border-b pt-[env(safe-area-inset-top)] md:border-b-0',
    setup ? '' : top
      ? 'md:sticky md:inset-auto md:top-0 md:flex md:items-center md:gap-4 md:h-15 md:border-b md:px-4'
      : `md:sticky md:inset-auto md:top-0 md:flex md:h-dvh md:flex-col md:p-3 ${prefs.nav === 'right' ? 'md:order-2 md:border-l' : 'md:border-r'}`,
  ].join(' ')
  const columns = top || setup ? '' : prefs.nav === 'right' ? 'md:grid md:grid-cols-[1fr_var(--side)]' : 'md:grid md:grid-cols-[var(--side)_1fr]'

  return (
    <div className={`${columns} md:[--nav:0px] ${top && !setup ? 'md:[--bar:calc(var(--spacing)*15)]' : 'md:[--bar:0px]'} ${full || below ? '[--bar:0px]' : '[--bar:calc(var(--spacing)*16+env(safe-area-inset-top))]'} ${full || !below ? '[--nav:0px]' : '[--nav:calc(4rem+env(safe-area-inset-bottom))]'}`}>
      <a href="#contenuto" onClick={(e) => { e.preventDefault(); focusMain() }} className="sr-only z-30 rounded-md bg-ink px-4 py-3 text-desk focus:not-sr-only focus:fixed focus:top-2 focus:left-2">
        Vai al contenuto
      </a>
      <div className={bar}>
        <p className={`hidden items-center gap-2.5 px-3 text-lg font-bold md:flex ${top ? '' : 'mb-3 pt-2'} ${icons ? 'justify-center px-0!' : ''}`} translate="no">
          <img src="/icon.svg" alt="" width={28} height={28} className="shrink-0 rounded-md" />
          <span className={icons ? 'sr-only' : 'truncate'}>{prefs.name}</span>
        </p>
        <nav aria-label="Sezioni">
          <ul className={`flex ${top ? 'md:gap-1' : 'md:block'}`}>
            {prefs.sections.filter((s) => s.on).map(({ id }) => {
              const { href, name, Icon } = sections[id]
              return (
                <li key={id} className="grow basis-0">
                  <a
                    href={`#${href}`}
                    title={icons ? name : undefined}
                    aria-current={path === href || (href === '/' && task) || (href === '/impostazioni' && settingsPage) ? 'page' : undefined}
                    className={`relative flex h-16 flex-col items-center justify-center gap-1 text-xs text-muted hover:text-ink aria-[current]:font-semibold aria-[current]:text-ink md:h-11 md:flex-row md:gap-3 md:rounded-md md:px-3 md:text-base md:hover:bg-ink/6 ${icons || top ? '' : 'md:justify-start'}`}
                  >
                    <Icon className="size-5 shrink-0" aria-hidden />
                    <span className={icons ? 'md:sr-only' : ''}>{name}</span>
                    {href === '/' && waiting > 0 && (
                      <span className={`absolute top-1.5 left-1/2 ml-2 min-w-5 rounded-xs bg-slip px-1 text-center text-xs font-bold text-slip-ink ${icons ? '' : 'md:static md:ml-auto md:text-sm'}`}>
                        {waiting}
                        <span className="sr-only"> da approvare</span>
                      </span>
                    )}
                  </a>
                </li>
              )
            })}
          </ul>
        </nav>
        {prefs.recent && !icons && !top && lists && lists.items.length > 0 && (
          <div className="mt-4 hidden min-h-0 grow overflow-y-auto overscroll-contain border-t border-line pt-3 md:block">
            <h2 className="px-3 pb-1 text-sm font-semibold text-muted">Recenti</h2>
            <TaskList items={lists.items} current={task} />
          </div>
        )}
      </div>
      <main tabIndex={-1} className="min-w-0 pb-(--nav) outline-none">
        <p role="status" className={online ? 'sr-only' : 'sticky top-(--bar) z-20 bg-ink px-4 py-2 text-center text-desk'}>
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

addEventListener('pointermove', (e) => {
  const tile = (e.target as Element).closest?.<HTMLElement>('.tile')
  if (!tile) return
  const box = tile.getBoundingClientRect()
  tile.style.setProperty('--x', `${e.clientX - box.x}px`)
  tile.style.setProperty('--y', `${e.clientY - box.y}px`)
}, { passive: true })

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <App />
  </StrictMode>,
)
