import { Blocks, BookText, ChevronLeft, Cloud, FileUp, Globe, Images, type LucideIcon, Mail, PenTool, Search } from 'lucide-react'
import { useState } from 'react'
import { type Data, ProviderPanel } from './Accounts'
import { api, useAction } from './lib'
import { ServicePanel } from './Services'
import { Button, buttonLink, Field, input, out, Panel, Problem } from './ui'

type Ready = { name: string; url: string; what: string; page: string; Icon: LucideIcon; token?: string }
/** MCP services that can be added with one press, or with a token of the owner's. */
const ready: Ready[] = [
  { name: 'Exa', url: 'https://mcp.exa.ai/mcp', what: 'Ricerca sul web pensata per gli assistenti.', page: 'https://exa.ai', Icon: Search },
  { name: 'Firecrawl', url: 'https://mcp.firecrawl.dev/v2/mcp', what: 'Legge siti che le pagine normali non mostrano.', page: 'https://firecrawl.dev', Icon: Globe },
  { name: 'Context7', url: 'https://mcp.context7.com/mcp', what: 'Documentazione aggiornata di librerie e programmi.', page: 'https://context7.com', Icon: BookText },
  { name: 'DeepWiki', url: 'https://mcp.deepwiki.com/mcp', what: 'Risponde a domande sui progetti pubblici di GitHub.', page: 'https://deepwiki.com', Icon: BookText },
  { name: 'Microsoft Learn', url: 'https://learn.microsoft.com/api/mcp', what: 'Guide ufficiali di Windows, Office e Azure.', page: 'https://learn.microsoft.com', Icon: BookText },
  { name: 'AWS Knowledge', url: 'https://knowledge-mcp.global.api.aws', what: 'Documentazione di Amazon Web Services.', page: 'https://aws.amazon.com', Icon: Cloud },
  { name: 'GitHub', url: 'https://api.githubcopilot.com/mcp/', what: 'Progetti, segnalazioni e modifiche del tuo account.', page: 'https://github.com/settings/personal-access-tokens', token: 'Token personale', Icon: Blocks },
  { name: 'Stripe', url: 'https://mcp.stripe.com', what: 'Pagamenti, clienti e fatture del tuo account.', page: 'https://dashboard.stripe.com/apikeys', token: 'Chiave con permessi limitati', Icon: Blocks },
]

const own = {
  google: ['Google', 'Gmail, Calendar e YouTube', Mail],
  instagram: ['Instagram', 'Post, commenti e pubblicazione di foto', Images],
  gokapi: ['Gokapi', 'Condividere file con un link', FileUp],
  figma: ['Figma', 'Leggere progetti e disegnare schermate', PenTool],
} as const

function Card({ href, name, what, on, Icon }: { href: string; name: string; what: string; on: boolean; Icon: LucideIcon }) {
  return (
    <li>
      <a href={href} className="tile rise flex h-full min-h-20 gap-3 rounded-lg border border-line bg-paper p-4">
        <Icon className="mt-0.5 size-6 shrink-0 text-carbon" aria-hidden />
        <span className="min-w-0 grow">
          <span className="flex flex-wrap justify-between gap-x-2"><strong className="wrap-anywhere">{name}</strong>{on && <span className="text-sm text-done">Attivo</span>}</span>
          <span className="block text-sm text-muted">{what}</span>
        </span>
      </a>
    </li>
  )
}

function Mcp({ preset, server, reload }: { preset?: Ready; server?: Data['mcp'][number]; reload: () => void }) {
  const [form, setForm] = useState({ name: preset?.name ?? server?.name ?? '', url: preset?.url ?? server?.url ?? '', token: '' })
  const { busy, error, run } = useAction()
  const set = (name: keyof typeof form) => (e: { target: { value: string } }) => setForm({ ...form, [name]: e.target.value })
  const custom = !preset && !server
  return (
    <Panel title={preset?.name ?? server?.name ?? 'Un altro servizio (MCP)'}>
      <p className="text-muted">{preset?.what ?? (server ? server.url : 'Molti servizi offrono un server MCP: con il suo indirizzo RustDot impara a usarli. Funzionano quelli raggiungibili via HTTP, anche con un token.')}</p>
      {preset && <p className="text-sm text-muted">Le richieste a questo servizio arrivano a {new URL(preset.url).host}. {preset.token ? '' : 'Ha risposto senza un account; può limitare quante volte lo usi.'} {out(preset.page, preset.token ? `Crea qui: ${preset.token.toLowerCase()}` : 'Il suo sito')}</p>}
      {server && <p className="text-done">Attivo, con {server.tools} strumenti. Decidi cosa può fare da solo in <a className="underline underline-offset-2" href="#/account?vista=permessi">Permessi</a>.</p>}
      <form className="space-y-4" onSubmit={(e) => {
        e.preventDefault()
        void run(async () => { await api('POST', '/api/mcp', form); reload(); if (custom) location.hash = '/account' })
      }}>
        {custom && <Field label="Nome">{(p) => <input {...p} required className={input} value={form.name} onChange={set('name')} />}</Field>}
        {custom && <Field label="Indirizzo">{(p) => <input {...p} required type="url" placeholder="https://esempio.it/mcp" className={input} value={form.url} onChange={set('url')} />}</Field>}
        {(custom || preset?.token) && <Field label={preset?.token ?? 'Token (se richiesto)'} hint="Resta cifrato su questo computer.">{(p) => <input {...p} type="password" required={!!preset?.token} autoComplete="off" className={input} value={form.token} onChange={set('token')} />}</Field>}
        <div className="flex flex-wrap gap-2">
          {(!server || preset) && <Button type="submit" look={server ? 'plain' : 'primary'} busy={busy}>{server ? 'Aggiorna i suoi strumenti' : 'Aggiungi'}</Button>}
          {server && <Button look="danger" disabled={busy} onClick={() => {
            if (confirm(`Togliere ${server.name}?`)) void run(async () => { await api('DELETE', `/api/mcp/${server.id}`); reload(); location.hash = '/account' })
          }}>Togli</Button>}
        </div>
      </form>
      <Problem>{error}</Problem>
    </Panel>
  )
}

/** Everything that can be connected, as cards: what is there, and one thing at a time. */
export function Catalogue({ data, reload, open }: { data: Data; reload: () => void; open: string }) {
  const [text, setText] = useState('')
  const provider = data.providers.find((p) => p.id === open)
  const service = data.services.find((s) => s.id === open)
  const at = (name: string) => `#/account?apri=${encodeURIComponent(name)}`
  if (open) {
    return (
      <>
        <a href="#/account" className={`${buttonLink('quiet')} -my-4 -ml-4 self-start`}><ChevronLeft className="size-5" aria-hidden />Tutti i servizi</a>
        {provider ? <ProviderPanel provider={provider} reload={reload} /> : service ? <ServicePanel service={service} reload={reload} /> : <Mcp key={open} preset={ready.find((r) => r.name === open)} server={data.mcp.find((m) => m.name === open)} reload={reload} />}
      </>
    )
  }
  const cards = [
    ...[...data.providers.map((p) => [p.id, p.accounts.length > 0] as const), ...data.services.map((s) => [s.id, !!s.label] as const)]
      .map(([id, on]) => ({ id: id as string, name: own[id][0] as string, what: own[id][1] as string, on, Icon: own[id][2] as LucideIcon })),
    ...ready.map((r) => ({ id: r.name, name: r.name, what: r.what + (r.token ? ' Serve un token.' : ''), on: data.mcp.some((m) => m.name === r.name), Icon: r.Icon })),
    ...data.mcp.filter((m) => !ready.some((r) => r.name === m.name)).map((m) => ({ id: m.name, name: m.name, what: m.url, on: true, Icon: Blocks })),
  ].filter((c) => `${c.name} ${c.what}`.toLowerCase().includes(text.trim().toLowerCase()))
  const groups = [['Attivi', cards.filter((c) => c.on)], ['Da aggiungere', cards.filter((c) => !c.on)]] as const
  return (
    <>
      <input type="search" aria-label="Cerca un servizio" placeholder="Cerca: posta, file, documentazione…" className={input} value={text} onChange={(e) => setText(e.target.value)} />
      {cards.length === 0 && <p>Nessun servizio con questo nome. Se ha un server MCP puoi aggiungerlo tu.</p>}
      {groups.map(([title, list]) => list.length > 0 && (
        <section key={title}>
          <h2 className="mb-2 text-lg font-bold">{title}</h2>
          <ul className="grid gap-3 sm:grid-cols-2">{list.map((c) => <Card key={c.id} href={at(c.id)} {...c} />)}</ul>
        </section>
      ))}
      <p className="text-muted">Web, memoria e automazioni sono già compresi. <a href={at('nuovo')} className="text-carbon underline underline-offset-2">Aggiungi un altro servizio con il suo indirizzo MCP</a>.</p>
    </>
  )
}
