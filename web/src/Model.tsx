import { useEffect, useState } from 'react'
import { type Cloud, keys, plans, Service } from './Cloud'
import { bestContext, contexts, contextMemory, enough, fit, fitText, type Hardware, uses } from './fit'
import { api, number, useAction, useData } from './lib'
import { Local } from './Local'
import { OtherServer } from './OtherServer'
import { Button, Choice, Field, input, More, out, Panel, Problem, Spinner } from './ui'

export type Model = { kind: string; url: string; model: string; context: number; service: string; effort: string; thinking: boolean; mac: string; engine: string; api_key?: string }
export type Offer = { name: string; label?: string; context: number; tools?: boolean; effort?: string[]; thinking?: boolean; kind?: string | null; size?: number; max?: number }
export type Server = { name: string; kind: string; url: string; models: Offer[]; home?: boolean; mac?: string }
export type Pick = { choice: Model | null; pick: (model: Model, offer: Offer) => void }

export const blank = { url: '', service: '', effort: '', thinking: false, mac: '', engine: '' }

/** How much the model keeps in mind: what each amount is good for, and what it costs here. */
function Context({ choice, offer, change }: { choice: Model; offer?: Offer; change: (context: number) => void }) {
  const { data } = useData<{ found: Hardware; chosen: Hardware | null }>('/api/hardware', () => false)
  const h = data && (data.chosen ?? data.found)
  const max = offer?.max ?? (choice.service ? offer?.context : undefined) ?? 2_000_000
  // a server started by the owner has its own, chosen when it started
  const fixed = !choice.service && !choice.engine && choice.kind === 'openai'
  const bytes = !fixed && !choice.service && h ? offer?.size : undefined
  const best = bytes ? bestContext(h!, choice.model, bytes, max) : Math.min(max, 65536)
  const words = { yes: ['Basta', 'text-done'], tight: ['Stretto', 'text-muted'], no: ['Non basta', 'text-danger'] } as const
  return (
    <section aria-labelledby="contesto" className="space-y-3">
      <div>
        <h3 id="contesto" className="font-semibold">Contesto: quanto tiene a mente</h3>
        <p className="text-sm text-muted">Si misura in token, circa tre quarti di parola. Dentro devono stare richiesta, strumenti, testi letti e risposta. Quando è pieno, i messaggi più vecchi vengono dimenticati.</p>
      </div>
      {fixed ? <p>Deve essere uguale a quello con cui hai avviato il server{offer ? `, che dichiara ${number(offer.context)}` : ''}.</p> : (
        <Choice label="Quanti token" value={String(choice.context)} options={contexts.filter((c) => c <= max).map((c) => [String(c), `${c / 1024}k${c === best ? ', consigliato' : ''}`] as const)} onChange={(c) => change(Number(c))} />
      )}
      <ul className="divide-y divide-line rounded-md border border-line px-3">
        {uses.map(([name, wanted]) => {
          const [word, color] = words[enough(choice.context, wanted)]
          return <li key={name} className="flex justify-between gap-3 py-1.5"><span>{name}</span><span className={`shrink-0 font-semibold ${color}`}>{word}</span></li>
        })}
      </ul>
      {bytes && (
        <p role="status">Occupa circa {contextMemory(choice.model, choice.context).toLocaleString('it-IT', { maximumFractionDigits: 1 })} GB oltre al modello. <span className={fit(h!, choice.model, bytes, choice.context) === 'big' ? 'text-danger' : 'text-muted'}>{fitText[fit(h!, choice.model, bytes, choice.context)]}.</span></p>
      )}
      {choice.service && <p className="text-sm text-muted">Con un servizio esterno ogni richiesta porta con sé questa conversazione: un contesto più basso consuma meno.</p>}
      <More title="Un numero preciso">
        <Field label="Token">
          {(p) => <input {...p} type="number" min={2048} max={max} className={input} value={choice.context} onChange={(e) => change(Number(e.target.value))} />}
        </Field>
      </More>
    </section>
  )
}

const places = { local: 'Questo computer', plan: 'Un mio abbonamento', key: 'Chiave API o altro server' } as const
type Place = keyof typeof places
const placeOf = (m: Model | null): Place => (!m ? 'local' : !m.service ? (m.engine || /127\.0\.0\.1|localhost/.test(m.url) ? 'local' : 'key') : (plans as readonly string[]).includes(m.service) ? 'plan' : 'key')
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
  useEffect(() => setSaved(false), [place])
  // what the current choice allows, also before its list has arrived
  const efforts = offer?.effort ?? (choice?.effort ? [choice.effort] : [])
  const here = choice && placeOf(choice) === place
  const same = JSON.stringify({ ...choice, api_key: '' }) === JSON.stringify({ ...current, api_key: '' })
  return (
    <Panel title="Scegli il modello">
      {current && <p>In uso: <strong translate="no">{current.model}</strong>{current.service && cloud.data && ` con ${cloud.data.find((s) => s.id === current.service)?.name}`}</p>}
      <Choice label="Dove gira" hint={place === 'local' ? 'Quello che scrivi e i tuoi account restano in casa.' : 'Con un servizio esterno, le richieste e i dati che servono per svolgerle passano da lì.'} value={place} options={Object.entries(places) as [Place, string][]} onChange={setPlace} />
      {place === 'local' && <Local choice={choice} pick={pick} />}
      {place !== 'local' && !cloud.data && !cloud.error && <p className="flex items-center gap-2 text-muted"><Spinner /> Controllo i servizi…</p>}
      {place !== 'local' && cloud.data && (
        <div>
          {(place === 'plan' ? plans : keys).flatMap((id) => cloud.data!.filter((s) => s.id === id)).map((s) => <Service key={s.id} service={s} reload={cloud.reload} choice={choice} pick={pick} />)}
          {place === 'key' && <More title="Un altro server" note="Anche in casa" open={!!choice && !choice.service && here === true}><div className="space-y-4"><OtherServer choice={choice} pick={pick} /></div></More>}
        </div>
      )}
      {choice && here && (
        <div className="space-y-5 border-t border-line pt-4">
          <p>Modello scelto: <strong translate="no">{offer?.label ?? choice.model}</strong></p>
          {efforts.length > 0 && (
            <Choice label="Quanto ragiona" hint="Ragionare costa token e tempo. «Poco» basta per posta, calendario e quasi tutto il resto." value={choice.effort} options={['', ...efforts].map((l) => [l, levels[l] ?? l] as const)} onChange={(effort) => change({ effort })} />
          )}
          <Context choice={choice} offer={offer} change={(context) => change({ context })} />
        </div>
      )}
      <Problem>{error || cloud.error}</Problem>
      <div className="sticky bottom-(--nav) -mx-4 -mb-4 flex flex-wrap items-center gap-3 rounded-b-lg border-t border-line bg-paper p-4">
        <Button look="primary" busy={busy} disabled={busy || !here} onClick={save}>{same && here ? 'Già in uso' : 'Usa questo modello'}</Button>
        <span role="status" className="text-done">{saved && 'Salvato: i prossimi incarichi usano questo.'}</span>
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
