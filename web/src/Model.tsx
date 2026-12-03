import { useEffect, useState } from 'react'
import { api, number, useAction, useData } from './lib'
import { Button, buttonLink, Choice, Field, input, link, More, Panel, Problem, Spinner, Toggle } from './ui'

export type Model = { kind: string; url: string; model: string; context: number; service: string; effort: string; thinking: boolean; mac: string; api_key?: string }
type Offer = { name: string; label?: string; context: number; tools?: boolean; effort?: string[]; thinking?: boolean; kind?: string | null }
type Server = { name: string; kind: string; url: string; models: Offer[]; home?: boolean; mac?: string }
type ServiceId = 'chatgpt' | 'claude' | 'opencode' | 'anthropic' | 'openai' | 'gemini' | 'openrouter'
type Cloud = { id: ServiceId; name: string; connected: boolean; label?: string | null; installed?: boolean; error?: string }

const blank = { url: '', service: '', effort: '', thinking: false, mac: '' }
const out = (href: string, text: string) => <a href={href} target="_blank" rel="noreferrer" className={link}>{text}</a>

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
          <Field label="Nome del modello" hint={<>Va bene qualunque modello di {out('https://ollama.com/search?c=tools', 'ollama.com che usa gli strumenti')}.</>}>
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

type Pick = { choice: Model | null; pick: (model: Model, offer: Offer) => void }

/** Servers on this computer, or at an address of the owner's. */
function Local({ choice, pick, own }: Pick & { own: boolean }) {
  const [servers, setServers] = useState<Server[]>()
  const [url, setUrl] = useState(own && choice && placeOf(choice) === 'key' ? choice.url : '')
  const [key, setKey] = useState('')
  const { busy, error, run } = useAction()
  const search = (body: object) => run(async () => {
    const found = await api<Server[]>('POST', '/api/models', body)
    setServers((old) => [...(old ?? []).filter((o) => !found.some((f) => f.url === o.url)), ...found])
  })
  const take = (server: Server, m: Offer) => pick({ ...blank, api_key: key, kind: server.kind, url: server.url, model: m.name, context: m.context, mac: server.mac && choice?.url === server.url ? choice.mac : '' }, m)
  useEffect(() => { if (!own) void search({}) }, [])
  useEffect(() => {
    // a good first choice: a server like llama.cpp already has its model in memory
    const usable = (servers ?? []).flatMap((s) => s.models.filter((m) => m.tools).map((m) => [s, m] as const))
    const best = usable.find(([s]) => s.kind === 'openai') ?? usable[0]
    if (!choice && best) take(...best)
  }, [servers])
  const ollama = servers?.find((s) => s.kind === 'ollama')
  const home = servers?.find((s) => s.home && s.url === choice?.url)
  return (
    <>
      {own ? (
        <form className="space-y-4" onSubmit={(e) => { e.preventDefault(); void search({ url, api_key: key }) }}>
          <Field label="Indirizzo" hint="Qualunque server compatibile con l’API di OpenAI, anche su un altro computer di casa.">
            {(p) => <input {...p} type="url" required placeholder="http://192.168.1.20:8000" className={input} value={url} onChange={(e) => setUrl(e.target.value)} />}
          </Field>
          <Field label="Chiave API (se richiesta)">
            {(p) => <input {...p} type="password" autoComplete="off" className={input} value={key} onChange={(e) => setKey(e.target.value)} />}
          </Field>
          <Button type="submit" busy={busy}>Cerca i modelli</Button>
        </form>
      ) : (
        <>
          {!servers && <p className="text-muted">{busy ? 'Cerco Ollama, llama.cpp e vLLM su questo computer…' : ''}</p>}
          {servers?.length === 0 && <p>Su questo computer non c’è ancora un programma per i modelli. Il più semplice è Ollama: {out('https://ollama.com/download', 'scaricalo e installalo')}, poi premi Cerca di nuovo.</p>}
          {servers?.length === 0 && <Button className="self-start" busy={busy} onClick={() => search({})}>Cerca di nuovo</Button>}
        </>
      )}
      {servers?.map((server) => (
        <fieldset key={server.url} className="border-t border-line pt-3">
          <legend className="float-left w-full font-semibold">{server.name} <span className="font-normal text-muted">{server.url}</span></legend>
          {server.models.length === 0 && <p className="clear-both text-muted">Nessun modello scaricato.</p>}
          {server.models.map((m) => (
            <label key={m.name} className="clear-both flex min-h-11 flex-wrap items-center gap-x-3 sm:flex-nowrap">
              <input type="radio" name="model" className="size-5 shrink-0 accent-carbon" checked={choice?.url === server.url && choice.model === m.name} onChange={() => take(server, m)} />
              <span className="min-w-0 grow basis-1/2 py-1 wrap-anywhere" translate="no">{m.name}</span>
              {!m.tools && <span className="ml-8 text-sm text-danger sm:ml-auto sm:shrink-0">Non sa usare gli strumenti</span>}
            </label>
          ))}
        </fieldset>
      ))}
      {choice && (home || choice.mac) && (
        <div className="space-y-3 border-t border-line pt-3">
          <Toggle
            label="Sveglialo quando serve"
            hint="Se quel computer dorme, RustDot gli manda il segnale di risveglio e aspetta che il modello risponda. Nel BIOS deve essere attivo Wake-on-LAN, e serve il cavo di rete."
            checked={!!choice.mac}
            onChange={(on) => pick({ ...choice, mac: on ? home?.mac || '00:00:00:00:00:00' : '' }, { name: choice.model, context: choice.context })}
          />
          {choice.mac && (
            <Field label="Indirizzo della sua scheda di rete" hint="L’ho letto dalla rete di casa, se quel computer era acceso.">
              {(p) => <input {...p} required spellCheck={false} className={`${input} font-mono`} value={choice.mac} onChange={(e) => pick({ ...choice, mac: e.target.value }, { name: choice.model, context: choice.context })} />}
            </Field>
          )}
        </div>
      )}
      {ollama && !own && <Download url={ollama.url} open={!servers!.some((s) => s.models.some((m) => m.tools))} onDone={() => void search({})} />}
      <Problem>{error}</Problem>
    </>
  )
}

const about: Record<ServiceId, { what: string; key?: [string, string]; note?: string }> = {
  chatgpt: { what: 'Usa il tuo piano ChatGPT, senza chiavi API.' },
  claude: {
    what: 'Usa il tuo abbonamento Claude attraverso Claude Code, il programma di Anthropic, se è installato su questo computer e ci hai già fatto l’accesso.',
    note: 'RustDot non vede né conserva il tuo accesso: avvia il programma al posto tuo. Anthropic non permette alle altre app di offrire l’accesso a Claude.ai e può cambiare queste regole. Se ti serve una strada sicura nel tempo, usa una chiave API.',
  },
  opencode: { what: 'L’abbonamento di OpenCode con molti modelli aperti. Si collega con la chiave che trovi nel tuo account.', key: ['https://opencode.ai/auth', 'Apri il tuo account OpenCode'] },
  anthropic: { what: 'I modelli Claude, pagati a consumo.', key: ['https://platform.claude.com/settings/keys', 'Crea una chiave su Anthropic'] },
  openai: { what: 'I modelli GPT, pagati a consumo.', key: ['https://platform.openai.com/api-keys', 'Crea una chiave su OpenAI'] },
  gemini: { what: 'I modelli Gemini. Google ha anche un livello gratuito, nel quale può usare quello che scrivi.', key: ['https://aistudio.google.com/apikey', 'Crea una chiave su Google AI Studio'] },
  openrouter: { what: 'Un solo account per centinaia di modelli di aziende diverse, pagati a consumo.', key: ['https://openrouter.ai/settings/keys', 'Crea una chiave su OpenRouter'] },
}

function ChatGpt({ again, refused }: { again: boolean; refused?: string }) {
  const { busy, error, run } = useAction()
  const [waiting, setWaiting] = useState('')
  const [url, setUrl] = useState('')
  useEffect(() => { if (refused) setWaiting('') }, [refused])
  const start = () => {
    // opened during the click, or the browser blocks it
    const page = window.open('', '_blank')
    void run(async () => {
      try {
        const { url } = await api<{ url: string }>('POST', '/api/chatgpt/login')
        setWaiting(url)
        if (page) page.location.href = url
      } catch (e) {
        page?.close()
        throw e
      }
    })
  }
  return (
    <div className="space-y-3">
      {again && <p className="text-danger">L’accesso è scaduto.</p>}
      <Button look="primary" busy={busy && !waiting} onClick={start}>Continua con ChatGPT</Button>
      {waiting && (
        <>
          <p role="status" className="flex items-center gap-2"><Spinner /> Aspetto che tu dia il permesso nella pagina di OpenAI…</p>
          <More title="L’ultima pagina non si apre?" open={!['127.0.0.1', 'localhost'].includes(location.hostname)}>
            <form className="space-y-3" onSubmit={(e) => { e.preventDefault(); void run(() => api('PUT', '/api/chatgpt/login', { url })) }}>
              <p>Succede quando fai l’accesso da un dispositivo diverso dal computer di RustDot. Dopo il permesso il browser prova ad aprire un indirizzo che comincia con 127.0.0.1: copialo dalla barra e incollalo qui.</p>
              <Field label="Indirizzo dell’ultima pagina">
                {(p) => <input {...p} type="url" required autoComplete="off" className={input} value={url} onChange={(e) => setUrl(e.target.value)} />}
              </Field>
              <Button type="submit" busy={busy}>Completa l’accesso</Button>
            </form>
          </More>
        </>
      )}
      <Problem>{error || (!waiting && refused)}</Problem>
    </div>
  )
}

function Service({ service, reload, choice, pick }: Pick & { service: Cloud; reload: () => void }) {
  const info = about[service.id]
  const [offers, setOffers] = useState<Offer[]>()
  const [key, setKey] = useState('')
  const [welcome, setWelcome] = useState(false)
  const { busy, error, run } = useAction()
  const mine = choice?.service === service.id
  useEffect(() => {
    if (!service.connected) return setOffers(undefined)
    void run(async () => {
      const found = await api<Offer[]>('GET', `/api/cloud/${service.id}`)
      setOffers(found)
      const now = mine && found.find((o) => o.name === choice.model)
      if (now) pick(choice, now) // to know how much it can reason
    })
    if (service.id === 'chatgpt' && !localStorage.getItem('piano-chatgpt')) setWelcome(true)
  }, [service.connected])
  const take = (name: string) => {
    const m = offers?.find((o) => o.name === name)
    if (!m) return
    // little reasoning is enough for an assistant, and it is what costs the most
    const effort = m.effort?.[0] ?? ''
    pick({ ...blank, service: service.id, kind: m.kind ?? '', model: m.name, context: Math.min(m.context, 100_000), effort, thinking: !!m.thinking }, m)
  }
  const forget = () => {
    if (confirm(`Scollegare ${service.name}?${mine ? ' Poi dovrai scegliere un altro modello.' : ''}`)) {
      void run(async () => { await api('DELETE', `/api/cloud/${service.id}`); reload() })
    }
  }
  return (
    <More title={service.name} note={service.connected ? (mine ? 'In uso' : 'Collegato') : service.id === 'claude' && !service.installed ? 'Non installato' : undefined} open={mine}>
      <div className="space-y-4">
        <p>{info.what}</p>
        {info.note && <p className="text-sm text-muted">{info.note}</p>}
        {service.connected && welcome && (
          <div className="rounded-md border border-done p-3">
            <p className="font-semibold">Stai usando il tuo piano ChatGPT</p>
            <p>Le richieste di RustDot useranno il tuo piano. Puoi controllare e limitare l’uso dalle {out('https://chatgpt.com/settings/usage', 'impostazioni di ChatGPT')}.</p>
            <Button className="mt-2" onClick={() => { localStorage.setItem('piano-chatgpt', '1'); setWelcome(false) }}>Ho capito</Button>
          </div>
        )}
        {service.connected ? (
          offers ? (
            <Field label="Modello">
              {(p) => (
                <select {...p} className={input} value={mine ? choice.model : ''} onChange={(e) => take(e.target.value)}>
                  <option value="" disabled>Scegli un modello…</option>
                  {mine && !offers.some((o) => o.name === choice.model) && <option value={choice.model}>{choice.model}</option>}
                  {offers.map((o) => <option key={o.name} value={o.name}>{o.label ?? o.name}</option>)}
                </select>
              )}
            </Field>
          ) : busy && <p className="flex items-center gap-2 text-muted"><Spinner /> Leggo i modelli…</p>
        ) : service.id === 'chatgpt' ? (
          <ChatGpt again={!!service.label} refused={service.error} />
        ) : service.id === 'claude' ? (
          <div className="space-y-3">
            {service.installed ? <p>Apri Claude Code sul computer di RustDot, fai lì l’accesso e poi torna qui.</p> : <p>{out('https://code.claude.com/docs/en/setup', 'Installa Claude Code')} sul computer di RustDot, fai lì l’accesso e poi torna qui.</p>}
            <Button onClick={reload}>Controlla di nuovo</Button>
          </div>
        ) : (
          <form className="space-y-3" onSubmit={(e) => { e.preventDefault(); void run(async () => { setOffers(await api<Offer[]>('PUT', `/api/cloud/${service.id}`, { key })); setKey(''); reload() }) }}>
            <a href={info.key![0]} target="_blank" rel="noreferrer" className={buttonLink()}>{info.key![1]}</a>
            <Field label="Chiave" hint="Resta cifrata su questo computer.">
              {(p) => <input {...p} type="password" required autoComplete="off" className={input} value={key} onChange={(e) => setKey(e.target.value)} />}
            </Field>
            <Button type="submit" look="primary" busy={busy}>Collega {service.name}</Button>
          </form>
        )}
        <Problem>{error}</Problem>
        {service.connected && service.id !== 'claude' && <Button look="danger" className="-ml-4" disabled={busy} onClick={forget}>Scollega {service.name}</Button>}
      </div>
    </More>
  )
}

const places = { local: 'Questo computer', plan: 'Un mio abbonamento', key: 'Chiave API o altro server' } as const
type Place = keyof typeof places
const plans: ServiceId[] = ['chatgpt', 'claude', 'opencode']
const placeOf = (m: Model | null): Place => (!m ? 'local' : !m.service ? (/127\.0\.0\.1|localhost/.test(m.url) ? 'local' : 'key') : plans.includes(m.service as ServiceId) ? 'plan' : 'key')
const levels: Record<string, string> = { '': 'Decide il modello', low: 'Poco', medium: 'Medio', high: 'Molto' }

export function ModelPanel({ current, reload }: { current: Model | null; reload: () => void }) {
  const [place, setPlace] = useState<Place>(placeOf(current))
  const [choice, setChoice] = useState<Model | null>(current)
  const [offer, setOffer] = useState<Offer>()
  const [saved, setSaved] = useState(false)
  const cloud = useData<Cloud[]>('/api/cloud')
  const { busy, error, run } = useAction()
  const pick = (model: Model, offer: Offer) => { setSaved(false); setChoice(model); setOffer(offer) }
  const change = (part: Partial<Model>) => { setSaved(false); setChoice({ ...choice!, ...part }) }
  const save = () => run(async () => {
    await api('PUT', '/api/model', choice)
    setSaved(true)
    reload()
  })
  // what the current choice allows, also before its list has arrived
  const efforts = offer?.effort ?? (choice?.effort ? [choice.effort] : [])
  const here = choice && placeOf(choice) === place
  return (
    <Panel title="Modello">
      {current && <p>In uso: <strong translate="no">{current.model}</strong>{current.service && cloud.data && ` con ${cloud.data.find((s) => s.id === current.service)?.name}`}</p>}
      <Choice label="Dove gira" hint={place === 'local' ? 'Quello che scrivi e i tuoi account restano in casa.' : 'Con un servizio esterno, le richieste e i dati che servono per svolgerle passano da lì.'} value={place} options={Object.entries(places) as [Place, string][]} onChange={setPlace} />
      {place === 'local' && <Local key="local" own={false} choice={choice} pick={pick} />}
      {place !== 'local' && !cloud.data && !cloud.error && <p className="flex items-center gap-2 text-muted"><Spinner /> Controllo i servizi…</p>}
      {place !== 'local' && (
        <div>
          {cloud.data?.filter((s) => plans.includes(s.id) === (place === 'plan')).map((s) => <Service key={s.id} service={s} reload={cloud.reload} choice={choice} pick={pick} />)}
          {place === 'key' && <More title="Un altro server" open={!!choice && !choice.service && here === true}><div className="space-y-4"><Local key="own" own choice={choice} pick={pick} /></div></More>}
        </div>
      )}
      {choice && here && (
        <div className="space-y-4 border-t border-line pt-4">
          {efforts.length > 0 && (
            <Choice label="Quanto ragiona" hint="Ragionare costa token e tempo. «Poco» basta per posta, calendario e quasi tutto il resto." value={choice.effort} options={['', ...efforts].map((l) => [l, levels[l] ?? l] as const)} onChange={(effort) => change({ effort })} />
          )}
          <Field label="Contesto (token)" hint={choice.service ? 'Quanta conversazione porta con sé ogni richiesta. Oltre questa soglia dimentica i messaggi più vecchi: più è bassa, meno spendi.' : choice.kind === 'ollama' ? 'Quanto testo il modello tiene a mente. Più è alto, più memoria video serve: con 8 GB parti da 16384.' : 'Deve essere uguale a quello con cui hai avviato il server.'}>
            {(p) => <input {...p} type="number" min={2048} max={2_000_000} className={input} value={choice.context} onChange={(e) => change({ context: Number(e.target.value) })} />}
          </Field>
        </div>
      )}
      <Problem>{error || cloud.error}</Problem>
      <div className="flex items-center gap-3">
        <Button look="primary" busy={busy} disabled={busy || !here} onClick={save}>Usa questo modello</Button>
        <span role="status" className="text-done">{saved && 'Salvato'}</span>
      </div>
    </Panel>
  )
}

type Usage = { model: string; input: number; output: number; cached: number; requests: number }

export function UsagePanel() {
  const { data, error } = useData<Usage[]>('/api/usage')
  return (
    <Panel title="Token degli ultimi 30 giorni">
      {data?.length === 0 && <p className="text-muted">Ancora nessuna richiesta.</p>}
      <ul className="divide-y divide-line">
        {data?.map((u) => (
          <li key={u.model} className="py-2 first:pt-0 last:pb-0">
            <p className="font-semibold wrap-anywhere" translate="no">{u.model}</p>
            <p className="text-sm text-muted tabular-nums">{number(u.requests)} richieste, {number(u.input)} letti{u.cached > 0 && ` (${Math.round((u.cached / u.input) * 100)}% dalla memoria)`}, {number(u.output)} scritti</p>
          </li>
        ))}
      </ul>
      <p className="text-sm text-muted">Posta, agenda e commenti aperti dai pulsanti della pagina iniziale non usano token.</p>
      <Problem>{error}</Problem>
    </Panel>
  )
}

/** ChatGPT asks to say it where one writes. */
export function PlanNote() {
  const { data } = useData<{ model: Model | null }>('/api/settings', () => false)
  if (data?.model?.service !== 'chatgpt') return null
  return <p className="mt-1.5 text-sm text-muted">Usi il tuo piano ChatGPT. {out('https://chatgpt.com/settings/usage', 'Gestisci l’uso')}</p>
}
