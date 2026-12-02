import { useEffect, useState } from 'react'
import { api, useAction, useData } from './lib'
import { NotificationsPanel } from './Notifications'
import { Button, Field, input, More, Page, Panel, Problem } from './ui'

type Model = { kind: string; url: string; model: string; context: number }
type Data = { model: (Model & { has_key: boolean }) | null; public_url: string; searx_url: string; memories: { id: number; text: string }[]; version: string }
type Server = { name: string; kind: string; url: string; models: { name: string; context: number; tools: boolean }[] }

function ModelPanel({ current, reload }: { current: Data['model']; reload: () => void }) {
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
      {servers?.length === 0 && <p>Su questo computer non risponde nessun server di modelli. Avvia Ollama, llama.cpp o vLLM, oppure indica un indirizzo qui sotto.</p>}
      {servers?.map((server) => (
        <fieldset key={server.url} className="border-t border-line pt-3">
          <legend className="float-left w-full font-semibold">{server.name} <span className="font-normal text-muted">{server.url}</span></legend>
          {server.models.length === 0 && <p className="clear-both text-muted">Nessun modello scaricato.</p>}
          {server.models.map((m) => (
            <label key={m.name} className="clear-both flex min-h-11 items-center gap-3">
              <input type="radio" name="model" className="size-5 shrink-0 accent-carbon" checked={choice?.url === server.url && choice.model === m.name} onChange={() => pick(server, m)} />
              <span className="min-w-0 wrap-anywhere" translate="no">{m.name}</span>
              {!m.tools && <span className="ml-auto shrink-0 text-sm text-danger">Non sa usare gli strumenti</span>}
            </label>
          ))}
        </fieldset>
      ))}
      {choice && (
        <Field label="Contesto (token)" hint={choice.kind === 'ollama' ? 'Quanto testo il modello tiene a mente. Più è alto, più memoria video serve: con 8 GB parti da 16384.' : 'Deve essere uguale a quello con cui hai avviato il server.'}>
          {(p) => <input {...p} type="number" min={2048} step={1024} className={input} value={choice.context} onChange={(e) => { setSaved(false); setChoice({ ...choice, context: Number(e.target.value) }) }} />}
        </Field>
      )}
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
        <Button look="primary" busy={busy} onClick={() => choice && save()}>Usa questo modello</Button>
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
    <Panel title="Indirizzi">
      <form className="space-y-4" onSubmit={(e) => {
        e.preventDefault()
        void run(async () => { await api('PUT', '/api/settings', { public_url: site, searx_url: searx }); setSaved(true) })
      }} onChange={() => setSaved(false)}>
        <Field label="Indirizzo pubblico di OpenBot" hint="Quello del tunnel Cloudflare. Serve per collegare gli account e per pubblicare foto.">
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

export function Settings() {
  const { data, error, reload } = useData<Data>('/api/settings')
  const action = useAction()
  return (
    <Page title="Impostazioni">
      <Problem>{error || action.error}</Problem>
      {data && (
        <>
          <ModelPanel current={data.model} reload={reload} />
          <NotificationsPanel />
          <AddressPanel data={data} />
          <Panel title="Memoria">
            {data.memories.length === 0 && <p>OpenBot non ha ancora memorizzato niente. In un incarico puoi scrivere «ricorda che…».</p>}
            <ul className="space-y-2">
              {data.memories.map((m) => (
                <li key={m.id} className="flex items-center justify-between gap-3">
                  <span className="min-w-0 wrap-anywhere">{m.text}</span>
                  <Button look="danger" disabled={action.busy} aria-label={`Dimentica: ${m.text}`} onClick={() => action.run(async () => { await api('DELETE', `/api/memories/${m.id}`); reload() })}>Dimentica</Button>
                </li>
              ))}
            </ul>
          </Panel>
          <div className="flex items-center justify-between">
            <Button disabled={action.busy} onClick={() => action.run(async () => { await api('POST', '/api/logout'); location.reload() })}>Esci da questo dispositivo</Button>
            <p className="text-sm text-muted">Versione {data.version}</p>
          </div>
        </>
      )}
    </Page>
  )
}
