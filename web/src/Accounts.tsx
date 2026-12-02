import { useState } from 'react'
import { api, useAction, useData } from './lib'
import { type Service, ServicePanel } from './Services'
import { Button, buttonLink, Copy, Field, input, More, Page, Panel, Problem } from './ui'

type Provider = { id: 'google' | 'instagram'; configured: boolean; redirect_uri: string; accounts: { id: number; label: string; error: string | null }[] }
type Tool = { name: string; label: string; group: string; policy: string; asks: 'always' | 'sometimes' | 'never' }
export type Data = { providers: Provider[]; services: Service[]; mcp: { id: number; name: string; url: string; tools: number }[]; tools: Tool[] }

const link = (href: string, text: string) => (
  <a href={href} target="_blank" rel="noreferrer" className="text-carbon underline underline-offset-2">{text}</a>
)

const about = {
  google: {
    name: 'Google',
    covers: 'Gmail, Calendar e YouTube',
    idName: 'ID client',
    secretName: 'Segreto client',
    steps: [
      <>Crea un progetto nella {link('https://console.cloud.google.com/projectcreate', 'console Google Cloud')}.</>,
      <>Attiva le API di {link('https://console.cloud.google.com/apis/library/gmail.googleapis.com', 'Gmail')}, {link('https://console.cloud.google.com/apis/library/calendar-json.googleapis.com', 'Calendar')} e {link('https://console.cloud.google.com/apis/library/youtube.googleapis.com', 'YouTube Data')}.</>,
      <>In {link('https://console.cloud.google.com/auth/overview', 'Google Auth Platform')} configura l’app con pubblico «Esterno», poi premi «Pubblica app». Se resta in «Test», l’accesso scade ogni 7 giorni.</>,
      <>In {link('https://console.cloud.google.com/auth/clients', 'Client')} crea un client di tipo «Applicazione web» e aggiungi l’URI di reindirizzamento scritto qui sotto.</>,
      <>Copia qui ID e segreto. Al primo collegamento Google avvisa che l’app non è verificata: è la tua, scegli «Avanzate» e prosegui.</>,
    ],
  },
  instagram: {
    name: 'Instagram',
    covers: 'post, commenti e pubblicazione di foto',
    idName: 'ID app Instagram',
    secretName: 'Segreto app Instagram',
    steps: [
      <>L’account Instagram deve essere professionale (Business o Creator): si cambia gratis dalle impostazioni di Instagram.</>,
      <>Crea un’app su {link('https://developers.facebook.com/apps', 'Meta for Developers')} e aggiungi il prodotto Instagram con «API con accesso a Instagram».</>,
      <>Nei ruoli dell’app aggiungi il tuo account come tester di Instagram e accetta l’invito dalle impostazioni di Instagram.</>,
      <>Nell’accesso aziendale aggiungi l’URI di reindirizzamento scritto qui sotto. Deve iniziare con https, quindi serve il tunnel.</>,
      <>Copia qui ID e segreto dell’app Instagram, che sono diversi da quelli dell’app Meta.</>,
    ],
  },
}

export function ProviderPanel({ provider, reload }: { provider: Provider; reload: () => void }) {
  const info = about[provider.id]
  const [id, setId] = useState('')
  const [secret, setSecret] = useState('')
  const { busy, error, run } = useAction()
  const connect = async () => {
    location.href = (await api<{ url: string }>('POST', `/api/providers/${provider.id}/connect`)).url
  }
  return (
    <Panel title={info.name}>
      <p className="text-muted">Per usare {info.covers}.</p>
      {provider.accounts.map((a) => (
        <div key={a.id} className="flex items-center justify-between gap-3 border-t border-line pt-3">
          <div className="min-w-0">
            <p className="truncate font-semibold" translate="no">{a.label}</p>
            <p className={a.error ? 'text-danger' : 'text-done'}>{a.error ? 'Accesso scaduto: collegalo di nuovo' : 'Collegato'}</p>
          </div>
          <Button look="danger" disabled={busy} onClick={() => {
            if (confirm(`Scollegare ${a.label}? OpenBot non potrà più usarlo.`)) void run(() => api('DELETE', `/api/accounts/${a.id}`))
          }}>Scollega</Button>
        </div>
      ))}
      {provider.configured && (
        <Button className="self-start" look={provider.accounts.length ? 'plain' : 'primary'} busy={busy} onClick={() => run(connect)}>
          {provider.accounts.length ? `Collega un altro account ${info.name} o rinnova l’accesso` : `Collega ${info.name}`}
        </Button>
      )}
      <More title={provider.configured ? 'Cambia le credenziali dell’app' : `Prepara ${info.name}`} note={provider.configured ? undefined : 'Una volta sola'}>
        <ol className="list-decimal space-y-2 pl-5">{info.steps.map((step, i) => <li key={i}>{step}</li>)}</ol>
        <form className="mt-4 space-y-4" onSubmit={(e) => {
          e.preventDefault()
          void run(async () => {
            await api('PUT', `/api/providers/${provider.id}`, { client_id: id, client_secret: secret })
            setId('')
            setSecret('')
            reload()
          })
        }}>
          <Field label="URI di reindirizzamento" hint="Dipende dall’indirizzo pubblico scelto nelle impostazioni.">
            {(p) => (
              <div className="flex gap-2">
                <input {...p} readOnly value={provider.redirect_uri} className={`${input} font-mono`} onFocus={(e) => e.target.select()} />
                <Copy text={provider.redirect_uri} />
              </div>
            )}
          </Field>
          <Field label={info.idName}>
            {(p) => <input {...p} required autoComplete="off" spellCheck={false} className={input} value={id} onChange={(e) => setId(e.target.value)} />}
          </Field>
          <Field label={info.secretName}>
            {(p) => <input {...p} required type="password" autoComplete="off" className={input} value={secret} onChange={(e) => setSecret(e.target.value)} />}
          </Field>
          <Button type="submit" busy={busy}>Salva le credenziali</Button>
        </form>
      </More>
      <Problem>{error}</Problem>
    </Panel>
  )
}

function McpPanel({ servers, reload }: { servers: Data['mcp']; reload: () => void }) {
  const blank = { name: '', url: '', token: '' }
  const [form, setForm] = useState(blank)
  const { busy, error, run } = useAction()
  const set = (name: keyof typeof blank) => (e: { target: { value: string } }) => setForm({ ...form, [name]: e.target.value })
  return (
    <Panel title="Altri servizi (MCP)">
      <p className="text-muted">Molti servizi offrono un server MCP: con il suo indirizzo OpenBot impara a usarli. Per ora funzionano quelli raggiungibili via HTTP, anche con un token.</p>
      {servers.map((s) => (
        <div key={s.id} className="flex items-center justify-between gap-3 border-t border-line pt-3">
          <div className="min-w-0">
            <p className="truncate font-semibold">{s.name}</p>
            <p className="truncate text-sm text-muted">Strumenti: {s.tools} · {s.url}</p>
          </div>
          <Button look="danger" disabled={busy} onClick={() => {
            if (confirm(`Togliere ${s.name}?`)) void run(async () => { await api('DELETE', `/api/mcp/${s.id}`); reload() })
          }}>Togli</Button>
        </div>
      ))}
      <More title="Aggiungi un servizio">
      <form className="space-y-4" onSubmit={(e) => {
        e.preventDefault()
        void run(async () => { await api('POST', '/api/mcp', form); setForm(blank); reload() })
      }}>
        <Field label="Nome">{(p) => <input {...p} required className={input} value={form.name} onChange={set('name')} />}</Field>
        <Field label="Indirizzo">{(p) => <input {...p} required type="url" placeholder="https://esempio.it/mcp" className={input} value={form.url} onChange={set('url')} />}</Field>
        <Field label="Token (se richiesto)">{(p) => <input {...p} type="password" autoComplete="off" className={input} value={form.token} onChange={set('token')} />}</Field>
        <Button type="submit" busy={busy}>Aggiungi il servizio</Button>
      </form>
      </More>
      <Problem>{error}</Problem>
    </Panel>
  )
}

const defaults = { always: 'Chiede (consigliato)', sometimes: 'Se serve (consigliato)', never: 'Da solo (consigliato)' }

export function Accounts({ query }: { query: URLSearchParams }) {
  const { data, error, reload } = useData<Data>('/api/accounts')
  const action = useAction()
  const groups = data ? [...new Set(data.tools.map((t) => t.group))] : []
  return (
    <Page title="Account" intro="OpenBot usa solo gli account che colleghi qui. Gli accessi restano cifrati su questo computer.">
      {query.get('ok') && <p role="status" className="font-semibold text-done">{query.get('ok')} è collegato.</p>}
      {sessionStorage.getItem('configura') && <p><a href={`#/configura?passo=${sessionStorage.getItem('configura')}`} className={buttonLink('primary')}>Torna alla configurazione</a></p>}
      {query.get('errore') && <Problem>Collegamento non riuscito: {query.get('errore')}</Problem>}
      <Problem>{error || action.error}</Problem>
      {data?.providers.map((p) => <ProviderPanel key={p.id} provider={p} reload={reload} />)}
      {data?.services.map((s) => <ServicePanel key={s.id} service={s} reload={reload} />)}
      {data && <McpPanel servers={data.mcp} reload={reload} />}
      {data && (
        <Panel title="Permessi">
          <p className="text-muted">Cosa può fare da solo e cosa deve chiederti. Spegni gli strumenti che non usi: i modelli piccoli lavorano meglio con poche scelte. «Se serve» vuol dire che chiede quando l’incarico ha già letto dati privati o testi scritti da altri.</p>
          <div>
          {groups.map((group) => {
            const tools = data.tools.filter((t) => t.group === group)
            const changed = tools.filter((t) => t.policy !== 'default').length
            return (
              <More key={group} title={group} note={changed ? `Modificati: ${changed}` : 'Consigliati'}>
                {tools.map((t) => (
                  <label key={t.name} className="flex min-h-13 items-center justify-between gap-3">
                    <span className="min-w-0 wrap-anywhere">{t.label}</span>
                    <select
                      className={`${input} w-52! shrink-0`}
                      value={t.policy}
                      onChange={(e) => action.run(async () => { await api('PUT', `/api/tools/${t.name}`, { policy: e.target.value }); reload() })}
                    >
                      <option value="default">{defaults[t.asks]}</option>
                      <option value="ask">Chiede sempre</option>
                      <option value="allow">Non chiede mai</option>
                      <option value="off">Spento</option>
                    </select>
                  </label>
                ))}
              </More>
            )
          })}
          </div>
        </Panel>
      )}
    </Page>
  )
}
