import { AudioLines, Bell, Bot, Brain, ChevronRight, Globe, LayoutDashboard, type LucideIcon, Palette, Power, Wand } from 'lucide-react'
import { type ReactNode, useState } from 'react'
import { api, useAction, useData } from './lib'
import { Assistant, Layout, Look, Profile } from './Look'
import { type Model, ModelPanel, UsagePanel } from './Model'
import { themes, usePrefs } from './prefs'
import { NotificationsPanel } from './Notifications'
import { AwakePanel, AutostartPanel, PasswordPanel, ProgramPanel } from './System'
import { TunnelPanel } from './Tunnel'
import { Button, Field, input, Page, Panel, Problem } from './ui'
import { VoicePanel } from './Voice'

export type Data = { model: Model | null; public_url: string; searx_url: string; memories: { id: number; text: string }[]; version: string }

function AddressPanel({ data }: { data: Data }) {
  const [site, setSite] = useState(data.public_url)
  const [searx, setSearx] = useState(data.searx_url)
  const [saved, setSaved] = useState(false)
  const { busy, error, run } = useAction()
  return (
    <Panel title="Altri indirizzi">
      <form className="space-y-4" onSubmit={(e) => {
        e.preventDefault()
        void run(async () => { await api('PUT', '/api/settings', { public_url: site, searx_url: searx }); setSaved(true) })
      }} onChange={() => setSaved(false)}>
        <Field label="Indirizzo pubblico di RustDot" hint="Lo scrive da solo l’accesso da fuori. Cambialo solo se usi un altro modo per arrivare qui.">
          {(p) => <input {...p} type="url" required className={input} value={site} onChange={(e) => setSite(e.target.value)} />}
        </Field>
        {site !== location.origin && <Button look="quiet" className="-ml-4" onClick={() => { setSite(location.origin); setSaved(false) }}>Usa {location.origin}</Button>}
        <Field label="Server SearXNG (facoltativo)" hint="Senza, la ricerca web usa DuckDuckGo, che a volte la blocca.">
          {(p) => <input {...p} type="url" className={input} value={searx} onChange={(e) => setSearx(e.target.value)} />}
        </Field>
        <Problem>{error}</Problem>
        <div className="flex items-center gap-3">
          <Button type="submit" busy={busy}>Salva gli indirizzi</Button>
          <span role="status" className="text-done">{saved && 'Salvato'}</span>
        </div>
      </form>
    </Panel>
  )
}

const back = { href: '#/impostazioni', name: 'Impostazioni' }

function Memories({ data, reload }: { data: Data; reload: () => void }) {
  const { busy, error, run } = useAction()
  const { name } = usePrefs()
  return (
    <Panel title="Memoria">
      {data.memories.length === 0 && <p>{name} non ha ancora memorizzato niente. In un incarico puoi scrivere «ricorda che…».</p>}
      <ul className="space-y-2">
        {data.memories.map((m) => (
          <li key={m.id} className="flex items-center justify-between gap-3">
            <span className="min-w-0 wrap-anywhere">{m.text}</span>
            <Button look="danger" disabled={busy} aria-label={`Dimentica: ${m.text}`} onClick={() => run(async () => { await api('DELETE', `/api/memories/${m.id}`); reload() })}>Dimentica</Button>
          </li>
        ))}
      </ul>
      <Problem>{error}</Problem>
    </Panel>
  )
}

function MemorySection() {
  const { data, reload } = useData<Data>('/api/settings')
  return data ? <Memories data={data} reload={reload} /> : null
}

/** The pages that need the stored settings. */
function WithData({ title, children }: { title: string; children: (data: Data, reload: () => void) => ReactNode }) {
  const { data, error, reload } = useData<Data>('/api/settings')
  return (
    <Page title={title} back={back}>
      <Problem>{error}</Problem>
      {data && children(data, reload)}
    </Page>
  )
}

function Index() {
  const { data } = useData<Data>('/api/settings')
  const prefs = usePrefs()
  const row = (href: string, Icon: LucideIcon, name: string, note: string) => (
    <li>
      <a href={href} className="flex min-h-16 items-center gap-4 px-4 py-2 hover:bg-ink/6">
        <Icon className="size-5 shrink-0 text-carbon" aria-hidden />
        <span className="min-w-0 grow">
          <span className="block font-semibold">{name}</span>
          <span className="block truncate text-sm text-muted">{note}</span>
        </span>
        <ChevronRight className="size-5 shrink-0 text-muted" aria-hidden />
      </a>
    </li>
  )
  return (
    <Page title="Impostazioni">
      <ul className="divide-y divide-line overflow-hidden rounded-lg border border-line bg-paper">
        {row('#/impostazioni/modello', Brain, 'Modello', data?.model?.model ?? 'Da scegliere')}
        {row('#/impostazioni/assistente', Bot, 'Assistente', `${prefs.name}: carattere, memoria`)}
        {row('#/impostazioni/voce', AudioLines, 'Voce', 'Dettatura e risposte lette ad alta voce')}
        {row('#/impostazioni/aspetto', Palette, 'Aspetto', `${themes[prefs.theme].name}: colori, caratteri, sfondo`)}
        {row('#/impostazioni/disposizione', LayoutDashboard, 'Disposizione', 'Menu, pagina iniziale, scorciatoie')}
        {row('#/impostazioni/accesso', Globe, 'Accesso', data?.public_url.startsWith('https') ? data.public_url.replace('https://', '') : 'Da fuori casa, password, dispositivi')}
        {row('#/impostazioni/notifiche', Bell, 'Notifiche', 'Su questo dispositivo')}
        {row('#/impostazioni/sistema', Power, 'Sistema', 'Avvio, sospensione, aggiornamenti')}
        {row('#/configura', Wand, 'Configurazione guidata', 'Ripercorri i passaggi iniziali')}
      </ul>
    </Page>
  )
}

export function Settings({ page }: { page: string }) {
  switch (page) {
    case 'modello': return <WithData title="Modello">{(data, reload) => <><ModelPanel current={data.model} reload={reload} /><UsagePanel /></>}</WithData>
    case 'assistente': return <Assistant><MemorySection /></Assistant>
    case 'voce': return <Page title="Voce" back={back}><VoicePanel /></Page>
    case 'aspetto': return <Look />
    case 'disposizione': return <Layout />
    case 'accesso': return <WithData title="Accesso">{(data) => <><TunnelPanel /><PasswordPanel /><AddressPanel key={data.public_url} data={data} /></>}</WithData>
    case 'notifiche': return <Page title="Notifiche" back={back}><NotificationsPanel /></Page>
    case 'sistema': return <Page title="Sistema" back={back}><AutostartPanel /><AwakePanel /><Profile /><ProgramPanel /></Page>
    default: return <Index />
  }
}
