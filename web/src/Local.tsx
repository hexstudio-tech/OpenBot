import { Cpu, HardDrive, MemoryStick, Monitor } from 'lucide-react'
import { useEffect, useState } from 'react'
import { DownloadCard } from './Download'
import { contexts, fit, fitText, gigabytes, type Hardware, QUANT, suggest } from './fit'
import { Library, type Source } from './Library'
import { api, useAction, useData } from './lib'
import { blank, type Model, type Offer, type Pick, type Server } from './Model'
import { Button, Field, input, More, out, Problem, Spinner, Tile } from './ui'

export type EngineId = 'ollama' | 'llama' | 'vllm' | 'airllm'
type Engines = {
  engines: { id: Exclude<EngineId, 'ollama'>; name: string; obstacle: string | null; installed: boolean; own: boolean }[]
  models: { engine: string; name: string; size: number }[]
  running: string | null
}

const amount = (gb: number) => `${gb.toLocaleString('it-IT', { maximumFractionDigits: 0 })} GB`

/** What the computer is made of. Found alone, and correctable: some cards hide their memory. */
function Computer({ found, chosen, reload }: { found: Hardware; chosen: Hardware | null; reload: () => void }) {
  const now = chosen ?? found
  const [draft, setDraft] = useState<{ gpu: string; vram: string; ram: string }>()
  const { busy, error, run } = useAction()
  const save = (body: Hardware | null) => run(async () => { await api('PUT', '/api/hardware', body); setDraft(undefined); reload() })
  const rows = [
    [Monitor, 'Scheda video', now.vram >= 2 ? `${now.gpu || 'Scheda video'}, ${amount(now.vram)}` : 'Nessuna che aiuti i modelli'],
    [MemoryStick, 'RAM', amount(now.ram)],
    [Cpu, 'Processore', now.cpu || 'Sconosciuto'],
    [HardDrive, 'Spazio libero', amount(found.disk)],
  ] as const
  return (
    <section aria-labelledby="computer">
      <h3 id="computer" className="font-semibold">Il computer di RustDot</h3>
      <dl className="mt-2 grid gap-x-4 gap-y-2 sm:grid-cols-2">
        {rows.map(([Icon, name, value]) => (
          <div key={name} className="flex min-w-0 items-center gap-2.5">
            <Icon className="size-5 shrink-0 text-carbon" aria-hidden />
            <div className="min-w-0"><dt className="text-sm text-muted">{name}</dt><dd className="truncate" title={value}>{value}</dd></div>
          </div>
        ))}
      </dl>
      {draft ? (
        <form className="mt-3 space-y-3 border-t border-line pt-3" onSubmit={(e) => {
          e.preventDefault()
          const vram = Number(draft.vram) || 0
          void save({ ...found, gpu: vram ? draft.gpu.trim() || found.gpu : '', maker: vram ? (/amd|radeon/i.test(draft.gpu) ? 'amd' : /intel|arc/i.test(draft.gpu) ? 'intel' : /apple|^m\d/i.test(draft.gpu) ? 'apple' : found.maker || 'nvidia') : '', vram, ram: Number(draft.ram) })
        }}>
          <Field label="Scheda video" hint="Per esempio RTX 4060 o Radeon RX 7800. Vuota se non c’è.">
            {(p) => <input {...p} className={input} value={draft.gpu} onChange={(e) => setDraft({ ...draft, gpu: e.target.value })} />}
          </Field>
          <div className="grid grid-cols-2 gap-3">
            <Field label="Memoria video (GB)">{(p) => <input {...p} type="number" min={0} max={4096} step="any" className={input} value={draft.vram} onChange={(e) => setDraft({ ...draft, vram: e.target.value })} />}</Field>
            <Field label="RAM (GB)">{(p) => <input {...p} type="number" required min={1} max={4096} step="any" className={input} value={draft.ram} onChange={(e) => setDraft({ ...draft, ram: e.target.value })} />}</Field>
          </div>
          <div className="flex flex-wrap gap-2">
            <Button type="submit" busy={busy}>Usa questi componenti</Button>
            <Button look="quiet" onClick={() => setDraft(undefined)}>Annulla</Button>
          </div>
        </form>
      ) : (
        <div className="mt-1 -ml-4 flex flex-wrap items-center">
          <Button look="quiet" onClick={() => setDraft({ gpu: now.gpu, vram: String(now.vram), ram: String(now.ram) })}>Correggi i componenti</Button>
          {chosen && <Button look="quiet" busy={busy} onClick={() => save(null)}>Rileggili dal computer</Button>}
        </div>
      )}
      <Problem>{error}</Problem>
    </section>
  )
}

const aboutEngine: Record<EngineId, { name: string; what: string }> = {
  ollama: { name: 'Ollama', what: 'Il più semplice da gestire, anche insieme ad altre app. Scarica dalla sua libreria e da Hugging Face.' },
  llama: { name: 'llama.cpp', what: 'Lo avvia RustDot quando serve e lo chiude dopo 15 minuti. Divide da solo il modello tra scheda video e RAM.' },
  vllm: { name: 'vLLM', what: 'Il più veloce con molte richieste insieme. Il modello deve stare tutto nella scheda video. Installazione da diversi GB.' },
  airllm: { name: 'AirLLM', what: 'Fa girare modelli più grandi della memoria rileggendoli dal disco a ogni parola: anche alcuni minuti per una frase. Usalo solo se un modello non entra nemmeno nella RAM.' },
}

export function Local({ choice, pick }: Pick) {
  const hardware = useData<{ found: Hardware; chosen: Hardware | null }>('/api/hardware', () => false)
  const engines = useData<Engines>('/api/engine', (e) => e.type === 'changed' || e.type === 'reload')
  const [servers, setServers] = useState<Server[]>()
  const [chosen, setChosen] = useState<EngineId>()
  const { busy, error, run } = useAction()
  const search = () => run(async () => setServers(await api<Server[]>('POST', '/api/models', {})))
  useEffect(() => void search(), [])
  const ollama = servers?.find((s) => s.kind === 'ollama')
  const engine = chosen ?? (servers && (ollama ? 'ollama' : 'llama'))
  const h = hardware.data && (hardware.data.chosen ?? hardware.data.found)

  const ready: [string, Offer, () => void][] = [
    ...(servers ?? []).flatMap((s) => s.models.map((m): [string, Offer, () => void] => [s.name, m, () => pick({ ...blank, kind: s.kind, url: s.url, model: m.name, context: m.context }, m)])),
    ...(engines.data?.models ?? []).map((m): [string, Offer, () => void] => {
      const offer: Offer = { name: m.name, context: 16384, size: m.size, tools: true }
      return [aboutEngine[m.engine as EngineId].name, offer, () => pick({ ...blank, kind: m.engine === 'llama' ? 'openai' : 'text', engine: m.engine, model: m.name, context: 16384 }, offer)]
    }),
  ]
  useEffect(() => {
    if (!servers || !engines.data) return
    // a good first choice: a server like llama.cpp already has its model in memory
    const best = ready.find(([place, m]) => m.tools && place !== 'Ollama') ?? ready.find(([, m]) => m.tools)
    if (!choice && best) best[2]()
    // after a reload, to know the size of the model in use
    const now = choice && ready.find(([place, m]) => m.name === choice.model && (place === 'Ollama') === (choice.kind === 'ollama'))
    if (now) pick(choice, now[1])
  }, [servers, !engines.data])

  const own = engines.data?.engines.find((e) => e.id === engine)
  const missing = engine === 'ollama' ? !ollama : own && !own.installed
  const source: Source | undefined = engine && { engine, url: ollama?.url ?? '' }
  const suggested = h ? suggest(h) : []
  const get = (model: string, quant = '') => run(() => api('POST', '/api/library', { ...source, model, quant }))
  const isReady = (name: string) => ready.some(([, m]) => m.name === name)

  if (!servers || !engines.data || !h) return <><p className="flex items-center gap-2 text-muted"><Spinner /> Guardo com’è fatto questo computer e quali modelli ha…</p><Problem>{error || hardware.error || engines.error}</Problem></>
  return (
    <>
      <Computer found={hardware.data!.found} chosen={hardware.data!.chosen} reload={hardware.reload} />

      {ready.length > 0 && (
        <fieldset className="border-t border-line pt-4">
          <legend className="float-left mb-2 w-full font-semibold">Modelli già pronti</legend>
          <div className="clear-both grid gap-2">
            {ready.map(([place, m, take]) => {
              const its = m.size ? fitText[fit(h, m.name, m.size, choice?.model === m.name ? choice.context : 16384)] : 'Già acceso: gestisce da solo la memoria'
              return (
                <Tile
                  key={place + m.name} name="model" title={<span translate="no">{m.name}</span>}
                  checked={choice?.model === m.name && (place === 'Ollama') === (choice.kind === 'ollama')}
                  onChange={take}
                  badge={[place, m.size && gigabytes(m.size)].filter(Boolean).join(', ')}
                  note={m.tools ? its : <span className="text-danger">Non sa usare gli strumenti: può solo conversare</span>}
                />
              )
            })}
          </div>
        </fieldset>
      )}

      <DownloadCard kinds={['model', 'program']} onDone={(result) => {
        void search()
        void engines.reload()
        if (result.model) pick({ ...blank, ...(result as Omit<Model, keyof typeof blank>) }, { name: String(result.model), context: 16384, tools: !!result.tools })
      }} />

      <More title={ready.length ? 'Scarica un altro modello' : 'Scarica un modello'} open={!ready.length}>
        <div className="space-y-5">
          <fieldset>
            <legend className="font-semibold">Programma che lo fa girare</legend>
            <p className="mb-2 text-sm text-muted">Se non sai quale scegliere, lascia quello già segnato.</p>
            <div className="grid gap-2 sm:grid-cols-2">
              {(Object.keys(aboutEngine) as EngineId[]).map((id) => {
                const e = engines.data!.engines.find((x) => x.id === id)
                return (
                  <Tile
                    key={id} name="engine" title={aboutEngine[id].name} checked={engine === id} disabled={!!e?.obstacle} onChange={() => setChosen(id)}
                    badge={e?.obstacle ? 'Non qui' : (id === 'ollama' ? ollama : e?.installed) ? <span className="text-done">Installato</span> : 'Da installare'}
                    note={e?.obstacle ?? aboutEngine[id].what}
                  />
                )
              })}
            </div>
            {engine === 'ollama' && !ollama && (
              <div className="mt-3 space-y-2">
                <p>{out('https://ollama.com/download', 'Scarica e installa Ollama')} sul computer di RustDot, poi torna qui.</p>
                <Button busy={busy} onClick={search}>Cerca di nuovo</Button>
              </div>
            )}
            {own && !own.installed && !own.obstacle && <Button className="mt-3" look="primary" busy={busy} onClick={() => run(() => api('POST', `/api/engine/${engine}`))}>Installa {own.name}</Button>}
            {own?.installed && !own.own && (
              <div className="mt-3">
                <p className="text-sm text-muted">Uso il {own.name} che hai già sul computer. Se è vecchio può non conoscere i modelli più recenti.</p>
                <Button className="mt-1" busy={busy} onClick={() => run(() => api('POST', `/api/engine/${engine}`))}>Installa una copia aggiornata</Button>
              </div>
            )}
            {own?.own && <Button className="mt-1 -ml-4" look="quiet" disabled={busy} onClick={() => {
              if (confirm(`Togliere ${own.name} da questo computer? I modelli scaricati restano.`)) void run(async () => { await api('DELETE', `/api/engine/${engine}`); await engines.reload() })
            }}>Disinstalla {own.name}</Button>}
          </fieldset>

          {!missing && (engine === 'ollama' || engine === 'llama') && (
            <section aria-labelledby="consigliati">
              <h3 id="consigliati" className="font-semibold">Consigliati per questo computer</h3>
              {suggested.length === 0 && <p className="text-muted">Con questa memoria nessun modello adatto lavora bene. Meglio un abbonamento o una chiave API.</p>}
              <ul className="mt-2 grid gap-2">
                {suggested.map((s) => {
                  const there = isReady(engine === 'ollama' ? s.ollama : `${s.repo}:${QUANT}`)
                  return (
                    <li key={s.ollama} className="tile flex flex-wrap items-center gap-x-4 gap-y-2 rounded-md border border-line p-3">
                      <div className="min-w-0 grow basis-60">
                        <p><strong>{s.size}</strong> <span className="text-muted" translate="no">{s.name}, {gigabytes(s.bytes)}</span></p>
                        <p className="text-sm text-muted">{fitText[s.fit]}</p>
                      </div>
                      {there ? <span className="text-done">Già pronto</span> : <Button disabled={busy} onClick={() => (engine === 'ollama' ? get(s.ollama) : get(s.repo, QUANT))}>Scarica</Button>}
                    </li>
                  )
                })}
              </ul>
              <p className="mt-2 text-sm text-muted">Fonte: {engine === 'ollama' ? out('https://ollama.com/library', 'libreria di Ollama') : out('https://huggingface.co/unsloth', 'Unsloth su Hugging Face')}. Il giudizio è una stima calcolata dalle memorie qui sopra.</p>
            </section>
          )}
          {!missing && source && <Library key={engine} source={source} hardware={h} context={contexts[1]} get={get} busy={busy} />}
        </div>
      </More>

      {engines.data.models.length > 0 && (
        <More title="Libera spazio" note={gigabytes(engines.data.models.reduce((n, m) => n + m.size, 0))}>
          <ul className="divide-y divide-line">
            {engines.data.models.map((m) => (
              <li key={m.engine + m.name} className="flex items-center justify-between gap-3 py-1">
                <span className="min-w-0 wrap-anywhere" translate="no">{m.name} <span className="text-sm text-muted">{gigabytes(m.size)}</span></span>
                <Button look="danger" disabled={busy} aria-label={`Elimina ${m.name}`} onClick={() => {
                  if (confirm(`Eliminare ${m.name}? Per usarlo di nuovo dovrai riscaricarlo.`)) void run(async () => { await api('DELETE', '/api/engine/model', { engine: m.engine, name: m.name }); await engines.reload() })
                }}>Elimina</Button>
              </li>
            ))}
          </ul>
        </More>
      )}
      <Problem>{error}</Problem>
    </>
  )
}
