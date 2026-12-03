import { type ReactNode, useEffect, useState } from 'react'
import { api, useAction } from './lib'
import { blank, type Offer, type Pick } from './Model'
import { Button, buttonLink, Field, input, More, out, Problem, Spinner } from './ui'

export const plans = ['chatgpt', 'claude', 'kimi-code', 'kimi', 'glm-plan', 'qwen-plan', 'qwen-tokens', 'opencode'] as const
export const keys = ['anthropic', 'openai', 'gemini', 'deepseek', 'moonshot', 'glm', 'qwen', 'openrouter'] as const
type ServiceId = (typeof plans)[number] | (typeof keys)[number]
export type Cloud = { id: ServiceId; name: string; connected: boolean; label?: string | null; installed?: boolean; error?: string }

const about: Record<ServiceId, { what: string; key?: [string, string]; note?: string; warn?: ReactNode }> = {
  chatgpt: { what: 'Usa il tuo piano ChatGPT, senza chiavi API.' },
  claude: {
    what: 'Usa il tuo abbonamento Claude attraverso Claude Code, il programma di Anthropic, se è installato su questo computer e ci hai già fatto l’accesso.',
    note: 'RustDot non vede né conserva il tuo accesso: avvia il programma al posto tuo. Anthropic non permette alle altre app di offrire l’accesso a Claude.ai e può cambiare queste regole. Se ti serve una strada sicura nel tempo, usa una chiave API.',
  },
  'kimi-code': {
    what: 'Usa il tuo abbonamento Kimi attraverso Kimi Code, il programma di Moonshot AI, se è installato su questo computer e ci hai già fatto l’accesso.',
    note: 'RustDot non vede il tuo accesso: avvia il programma al posto tuo, senza i suoi strumenti. La conversazione passa da un comando, quindi qui il contesto è più corto che con la chiave. Kimi Code conserva queste conversazioni nella sua cronologia.',
  },
  kimi: { what: 'Lo stesso abbonamento Kimi, con la chiave che crei nel tuo account. Permette conversazioni più lunghe.', key: ['https://www.kimi.com/code/console', 'Crea una chiave nel tuo account Kimi'] },
  'glm-plan': {
    what: 'L’abbonamento di Z.ai per i modelli GLM. Si collega con la chiave del tuo account.',
    key: ['https://z.ai/manage-apikey/apikey-list', 'Crea una chiave su Z.ai'],
    warn: <>Le regole di questo piano permettono solo {out('https://docs.z.ai/devpack/usage-policy', 'un elenco di programmi')}, e RustDot non c’è. Z.ai può limitare o chiudere l’account. Per stare tranquillo usa la chiave a consumo, in «Chiave API o altro server».</>,
  },
  'qwen-plan': {
    what: 'L’abbonamento di Alibaba Cloud per programmare, con Qwen e altri modelli.',
    key: ['https://modelstudio.console.alibabacloud.com/', 'Apri Model Studio'],
    warn: <>Alibaba lo riserva agli {out('https://www.alibabacloud.com/help/en/model-studio/coding-plan', 'strumenti per programmare')} e vieta l’uso automatico, come le automazioni di RustDot. Può sospendere il piano o la chiave. La chiave a consumo non ha questo limite.</>,
  },
  'qwen-tokens': {
    what: 'L’abbonamento di Alibaba Cloud a quantità di token, con Qwen e altri modelli.',
    key: ['https://modelstudio.console.alibabacloud.com/', 'Apri Model Studio'],
    warn: <>È pensato per l’uso interattivo: prima di usarlo con le automazioni leggi {out('https://www.alibabacloud.com/help/en/model-studio/token-plan-overview', 'le sue regole')}.</>,
  },
  moonshot: { what: 'I modelli Kimi di Moonshot AI, pagati a consumo.', key: ['https://platform.kimi.ai/console/api-keys', 'Crea una chiave su Kimi'] },
  glm: { what: 'I modelli GLM di Z.ai, pagati a consumo.', key: ['https://z.ai/manage-apikey/apikey-list', 'Crea una chiave su Z.ai'] },
  qwen: { what: 'I modelli Qwen di Alibaba Cloud, pagati a consumo. La chiave deve essere della regione internazionale (Singapore).', key: ['https://modelstudio.console.alibabacloud.com/', 'Apri Model Studio'] },
  deepseek: { what: 'I modelli DeepSeek, pagati a consumo. DeepSeek non vende abbonamenti da collegare ad altri programmi: questa è l’unica strada.', key: ['https://platform.deepseek.com/api_keys', 'Crea una chiave su DeepSeek'] },
  opencode: { what: 'L’abbonamento di OpenCode con molti modelli aperti. Si collega con la chiave che trovi nel tuo account.', key: ['https://opencode.ai/auth', 'Apri il tuo account OpenCode'] },
  anthropic: { what: 'I modelli Claude, pagati a consumo.', key: ['https://platform.claude.com/settings/keys', 'Crea una chiave su Anthropic'] },
  openai: { what: 'I modelli GPT, pagati a consumo.', key: ['https://platform.openai.com/api-keys', 'Crea una chiave su OpenAI'] },
  gemini: { what: 'I modelli Gemini. Google ha anche un livello gratuito, nel quale può usare quello che scrivi.', key: ['https://aistudio.google.com/apikey', 'Crea una chiave su Google AI Studio'] },
  openrouter: { what: 'Un solo account per centinaia di modelli di aziende diverse, pagati a consumo.', key: ['https://openrouter.ai/settings/keys', 'Crea una chiave su OpenRouter'] },
}

/** Signed in by their own program: where to get it, and the command for the account. */
const programs: Partial<Record<ServiceId, [string, string]>> = {
  claude: ['https://code.claude.com/docs/en/setup', 'claude'],
  'kimi-code': ['https://moonshotai.github.io/kimi-code/en/guides/getting-started', 'kimi login'],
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

export function Service({ service, reload, choice, pick }: Pick & { service: Cloud; reload: () => void }) {
  const info = about[service.id]
  const [offers, setOffers] = useState<Offer[]>()
  const [key, setKey] = useState('')
  const [welcome, setWelcome] = useState(false)
  const { busy, error, run } = useAction()
  const mine = choice?.service === service.id
  const program = programs[service.id]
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
    <More title={service.name} note={service.connected ? (mine ? 'In uso' : 'Collegato') : programs[service.id] && !service.installed ? 'Non installato' : undefined} open={mine}>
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
        ) : program ? (
          <div className="space-y-3">
            <p>{service.installed ? `Apri ${service.name}` : out(program[0], `Installa ${service.name}`)} sul computer di RustDot, fai lì l’accesso con <code className="rounded bg-ink/8 px-1 font-mono">{program[1]}</code> e poi torna qui.</p>
            <Button onClick={reload}>Controlla di nuovo</Button>
          </div>
        ) : (
          <form className="space-y-3" onSubmit={(e) => { e.preventDefault(); void run(async () => { setOffers(await api<Offer[]>('PUT', `/api/cloud/${service.id}`, { key })); setKey(''); reload() }) }}>
            {info.warn && <p className="rounded-md border border-danger p-3"><strong>Prima di collegarlo.</strong> {info.warn}</p>}
            <a href={info.key![0]} target="_blank" rel="noreferrer" className={buttonLink()}>{info.key![1]}</a>
            <Field label="Chiave" hint="Resta cifrata su questo computer.">
              {(p) => <input {...p} type="password" required autoComplete="off" className={input} value={key} onChange={(e) => setKey(e.target.value)} />}
            </Field>
            <Button type="submit" look="primary" busy={busy}>Collega {service.name}</Button>
          </form>
        )}
        <Problem>{error}</Problem>
        {service.connected && !program && <Button look="danger" className="-ml-4" disabled={busy} onClick={forget}>Scollega {service.name}</Button>}
      </div>
    </More>
  )
}
