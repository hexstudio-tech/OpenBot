import { Bell, Bot, Brain, ChevronRight, Globe, LayoutDashboard, type LucideIcon, Palette, Power, Wand } from 'lucide-react'
import { type ReactNode, useEffect, useState } from 'react'
import { api, useAction, useData } from './lib'
import { Assistant, Layout, Look, Profile } from './Look'
import { themes, usePrefs } from './prefs'
import { NotificationsPanel } from './Notifications'
import { AutostartPanel, PasswordPanel, ProgramPanel } from './System'
import { TunnelPanel } from './Tunnel'
import { Button, Choice, Field, input, link, More, Page, Panel, Problem } from './ui'

type Model = { kind: string; url: string; model: string; context: number }
export type Data = { model: (Model & { has_key: boolean }) | null; public_url: string; searx_url: string; memories: { id: number; text: string }[]; version: string }
type Server = { name: string; kind: string; url: string; models: { name: string; context: number; tools: boolean }[] }

// download sizes from ollama.com, all able to use tools
const suggested = [['qwen3:4b', 'Leggero', '2,5 GB'], ['ornith-1.5:9b', 'Equilibrato', '6,6 GB'], ['qwen3.8:27b', 'Più capace', '18 GB']] as const

function Download({ url, open, onDone }: { url: string; open: boolean; onDone: () => void }) {
  const { data } = useData<{ model?: string; percent?: number; done?: boolean; error?: string } | null>('/api/models/pull', (e) => e.type === 'pull' || e.type === 'reload')
  const [model, setModel] = useState<string>(suggested[1][0])
  const { busy, error, run } = useAction()
  const running = data?.percent !== undefined
  useEffect(() => { if (data?.done) onDone() }, [data?.done])
  return (
    <More title="Scarica un modello" open={open || running}>
      {running ? (
        <div className="space-y-2">
          <p>Scarico <strong translate="no">{data!.model}</strong>: {data!.percent}%. Puoi chiudere la pagina, continua da solo.</p>
          <progress className="h-2 w-full accent-carbon" max={100} value={data!.percent} aria-label="Avanzamento" />
        </div>
      ) : (
        <form className="space-y-4" onSubmit={(e) => { e.preventDefault(); void run(() => api('POST', '/api/models/pull', { url, model })) }}>
          <Choice label="Quale" hint="Scegline uno più piccolo della memoria della tua scheda video, altrimenti sarà lento." value={model} options={suggested.map(([id, name, size]) => [id, `${name}, ${size}`] as const)} onChange={setModel} />
          <Field label="Nome del modello" hint={<>Va bene qualunque modello di <a href="https://ollama.com/search?c=tools" target="_blank" rel="noreferrer" className={link}>ollama.com che usa gli strumenti</a>.</>}>
            {(p) => <input {...p} required autoCapitalize="none" spellCheck={false} className={input} value={model} onChange={(e) => setModel(e.target.value)} />}
          </Field>
          <Button type="submit" busy={busy}>Scarica il modello</Button>
        </form>
      )}
      <p role="status" className={data?.done ? 'mt-2 text-done' : 'sr-only'}>{data?.done && `${data.model} è pronto.`}</p>
      <Problem>{error || (data?.error && `${data.model} non è stato scaricato: ${data.error}`)}</Problem>
    </More>
  )
}

export function ModelPanel({ current, reload }: { current: Data['model']; reload: () => void }) {
  const [servers, setServers] = useState<Server[]>()
  const [choice, setChoice] = useState<Model | null>(current)
  const [url, setUrl] = useState('')
  const [key, setKey] = useState('')
  const [saved, setSaved] = useState(false)
  const { busy, error, run } = useAction()
  const search = (body: object) => run(async () => {
    const found = await api<Server[]>('POST', '/api/models', body)
    setServers((old) => [...(old ?? []).filter((o) => !found.some((f) => f.url === o.url)), ...found])
  })
  useEffect(() => void search({}), [])
  useEffect(() => {
    // a good first choice: a server like llama.cpp already has its model in memory
    const usable = (servers ?? []).flatMap((s) => s.models.filter((m) => m.tools).map((m) => [s, m] as const))
    const best = usable.find(([s]) => s.kind === 'openai') ?? usable[0]
    if (!choice && best) pick(...best)
  }, [servers])
  const ollama = servers?.find((s) => s.kind === 'ollama')

  const pick = (server: Server, m: Server['models'][number]) => {
    setSaved(false)
    setChoice({ kind: server.kind, url: server.url, model: m.name, context: m.context })
  }
  const save = () => run(async () => {
    await api('PUT', '/api/model', { ...choice, api_key: key })
    setSaved(true)
    reload()
  })
  return (
    <Panel title="Modello">
      {current && <p>In uso: <strong translate="no">{current.model}</strong></p>}
      {!servers && <p className="text-muted">{busy ? 'Cerco Ollama, llama.cpp e vLLM su questo computer…' : ''}</p>}
      {servers?.length === 0 && <p>Su questo computer non c’è ancora un programma per i modelli. Il più semplice è Ollama: <a href="https://ollama.com/download" target="_blank" rel="noreferrer" className={link}>scaricalo e installalo</a>, poi premi Cerca di nuovo.</p>}
      {servers?.length === 0 && <Button className="self-start" busy={busy} onClick={() => search({})}>Cerca di nuovo</Button>}
      {servers?.map((server) => (
        <fieldset key={server.url} className="border-t border-line pt-3">
          <legend className="float-left w-full font-semibold">{server.name} <span className="font-normal text-muted">{server.url}</span></legend>
          {server.models.length === 0 && <p className="clear-both text-muted">Nessun modello scaricato.</p>}
          {server.models.map((m) => (
            <label key={m.name} className="clear-both flex min-h-11 flex-wrap items-center gap-x-3 sm:flex-nowrap">
              <input type="radio" name="model" className="size-5 shrink-0 accent-carbon" checked={choice?.url === server.url && choice.model === m.name} onChange={() => pick(server, m)} />
              <span className="min-w-0 grow basis-1/2 py-1 wrap-anywhere" translate="no">{m.name}</span>
              {!m.tools && <span className="ml-8 text-sm text-danger sm:ml-auto sm:shrink-0">Non sa usare gli strumenti</span>}
            </label>
          ))}
        </fieldset>
      ))}
      {choice && (
        <Field label="Contesto (token)" hint={choice.kind === 'ollama' ? 'Quanto testo il modello tiene a mente. Più è alto, più memoria video serve: con 8 GB parti da 16384.' : 'Deve essere uguale a quello con cui hai avviato il server.'}>
          {(p) => <input {...p} type="number" min={2048} step={1024} className={input} value={choice.context} onChange={(e) => { setSaved(false); setChoice({ ...choice, context: Number(e.target.value) }) }} />}
        </Field>
      )}
      {ollama && <Download url={ollama.url} open={!servers!.some((s) => s.models.some((m) => m.tools))} onDone={() => void search({})} />}
      <More title="Usa un altro server">
        <div className="space-y-4">
          <Field label="Indirizzo" hint="Qualunque server compatibile con l’API di OpenAI, anche su un altro computer.">
            {(p) => <input {...p} type="url" placeholder="http://192.168.1.20:8000" className={input} value={url} onChange={(e) => setUrl(e.target.value)} />}
          </Field>
          <Field label="Chiave API (se richiesta)">
            {(p) => <input {...p} type="password" autoComplete="off" className={input} value={key} onChange={(e) => setKey(e.target.value)} />}
          </Field>
          <Button disabled={busy || !url} onClick={() => search({ url, api_key: key })}>Cerca i modelli</Button>
        </div>
      </More>
      <Problem>{error}</Problem>
      <div className="flex items-center gap-3">
        <Button look="primary" busy={busy} disabled={busy || !choice} onClick={save}>Usa questo modello</Button>
        <span role="status" className="text-done">{saved && 'Salvato'}</span>
      </div>
    </Panel>
  )
}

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
        <Field label="Indirizzo pubblico di OpenBot" hint="Lo scrive da solo l’accesso da fuori. Cambialo solo se usi un altro modo per arrivare qui.">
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
        {row('#/impostazioni/aspetto', Palette, 'Aspetto', `${themes[prefs.theme].name}: colori, caratteri, sfondo`)}
        {row('#/impostazioni/disposizione', LayoutDashboard, 'Disposizione', 'Menu, pagina iniziale, scorciatoie')}
        {row('#/impostazioni/accesso', Globe, 'Accesso', data?.public_url.startsWith('https') ? data.public_url.replace('https://', '') : 'Da fuori casa, password, dispositivi')}
        {row('#/impostazioni/notifiche', Bell, 'Notifiche', 'Su questo dispositivo')}
        {row('#/impostazioni/sistema', Power, 'Sistema', 'Avvio, aggiornamenti, profilo')}
        {row('#/configura', Wand, 'Configurazione guidata', 'Ripercorri i passaggi iniziali')}
      </ul>
    </Page>
  )
}

export function Settings({ page }: { page: string }) {
  switch (page) {
    case 'modello': return <WithData title="Modello">{(data, reload) => <ModelPanel current={data.model} reload={reload} />}</WithData>
    case 'assistente': return <Assistant><MemorySection /></Assistant>
    case 'aspetto': return <Look />
    case 'disposizione': return <Layout />
    case 'accesso': return <WithData title="Accesso">{(data) => <><TunnelPanel /><PasswordPanel /><AddressPanel key={data.public_url} data={data} /></>}</WithData>
    case 'notifiche': return <Page title="Notifiche" back={back}><NotificationsPanel /></Page>
    case 'sistema': return <Page title="Sistema" back={back}><AutostartPanel /><Profile /><ProgramPanel /></Page>
    default: return <Index />
  }
}
