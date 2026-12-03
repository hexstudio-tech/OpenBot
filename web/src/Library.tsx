import { Search } from 'lucide-react'
import { useState } from 'react'
import { fit, fitText, gigabytes, type Hardware } from './fit'
import { api, number, useAction } from './lib'
import type { EngineId } from './Local'
import { Button, Choice, Field, input, out, Problem, Spinner } from './ui'

export type Source = { engine: EngineId; url: string }
type Found = { id: string; author: string; name: string; params: number | null; context: number | null; tools: boolean; downloads: number | null }
type Version = { name: string; size: number }
type Get = (model: string, quant?: string) => Promise<unknown>

/** The versions of one model: the same thing, more or less compressed. */
function Versions({ model, source, hardware, context, get, busy }: { model: Found; source: Source; hardware: Hardware; context: number; get: Get; busy: boolean }) {
  const [list, setList] = useState<Version[]>()
  const [all, setAll] = useState(false)
  const { busy: reading, error, run } = useAction()
  const open = () => !list && void run(async () => setList(await api<Version[]>('GET', `/api/library/versions?repo=${encodeURIComponent(model.id)}&engine=${source.engine}`)))
  // among those that fit, the largest up to a size after which nobody notices the difference
  const good = list?.filter((v) => /^(UD-)?Q[4-6]/.test(v.name) && fit(hardware, model.name, v.size, context) !== 'big')
  const best = good?.filter((v) => /Q4_K/.test(v.name)).at(-1) ?? good?.[0]
  return (
    <details onToggle={(e) => e.currentTarget.open && open()} className="group border-t border-line">
      <summary className="min-h-13 list-none py-2 [&::-webkit-details-marker]:hidden">
        <span className="block font-semibold wrap-anywhere group-open:text-carbon" translate="no">{model.name}</span>
        <span className="block text-sm text-muted">
          di {model.author}{model.params ? `, ${(model.params / 1e9).toLocaleString('it-IT', { maximumFractionDigits: model.params < 1e10 ? 1 : 0 })} miliardi di parametri` : ''}{model.downloads ? `, scaricato ${number(model.downloads)} volte` : ''}
          {!model.tools && <span className="text-danger">. Non sa usare gli strumenti</span>}
        </span>
      </summary>
      <div className="pb-3">
        {reading && <p className="flex items-center gap-2 text-muted"><Spinner /> Leggo le versioni…</p>}
        {list?.length === 0 && <p>Non ci sono versioni adatte a questo programma.</p>}
        <ul className="divide-y divide-line">
          {(best && !all ? [best] : list)?.map((v) => {
            const its = fit(hardware, model.name, v.size, context)
            const heavy = source.engine === 'vllm' && its !== 'fast'
            return (
              <li key={v.name} className="flex items-center gap-3 py-1.5">
                <span className="min-w-0 grow">
                  <span className="block"><span translate="no">{v.name || 'Originale'}</span>, {gigabytes(v.size)}{v === best && <strong className="text-done"> Consigliata</strong>}</span>
                  <span className={`block text-sm ${its === 'big' || heavy ? 'text-danger' : 'text-muted'}`}>{source.engine === 'airllm' ? 'Molto lento, letto dal disco a ogni parola' : heavy ? 'Non sta nella scheda video: con vLLM non parte' : fitText[its]}</span>
                </span>
                <Button disabled={busy} aria-label={`Scarica ${model.name} ${v.name}`} onClick={() => get(source.engine === 'ollama' ? `hf.co/${model.id}:${v.name}` : model.id, source.engine === 'ollama' ? '' : v.name)}>Scarica</Button>
              </li>
            )
          })}
        </ul>
        {best && !all && list!.length > 1 && <Button look="quiet" className="-ml-4" onClick={() => setAll(true)}>Mostra tutte le {list!.length} versioni</Button>}
        <p className="mt-1 text-sm">{out(`https://huggingface.co/${model.id}`, 'Pagina del modello e licenza')}</p>
        <Problem>{error}</Problem>
      </div>
    </details>
  )
}

const places = { unsloth: 'Unsloth', all: 'Tutto Hugging Face', ollama: 'Libreria di Ollama' } as const

/** Any model, from where it is published. */
export function Library({ source, hardware, context, get, busy }: { source: Source; hardware: Hardware; context: number; get: Get; busy: boolean }) {
  const [place, setPlace] = useState<keyof typeof places>('unsloth')
  const [text, setText] = useState('')
  const [found, setFound] = useState<Found[]>()
  const search = useAction()
  const hub = place !== 'ollama'
  const options = (Object.entries(places) as [keyof typeof places, string][]).filter(([id]) => id !== 'ollama' || source.engine === 'ollama')
  const hints = {
    unsloth: 'Versioni compresse con cura da Unsloth, uno dei nomi più usati: un buon punto di partenza.',
    all: 'Tutti gli autori. Chiunque può pubblicare: guarda chi è e quante volte è stato scaricato.',
    ollama: 'I modelli scelti da Ollama. Scrivi il nome come nella sua pagina, per esempio qwen3.5:9b.',
  }
  return (
    <section aria-labelledby="cerca-modello" className="space-y-3">
      <h3 id="cerca-modello" className="font-semibold">Scegli tu un altro modello</h3>
      <Choice label="Da dove" hint={hints[place]} value={place} options={options} onChange={(p) => { setPlace(p); setFound(undefined) }} />
      <form className="space-y-3" onSubmit={(e) => {
        e.preventDefault()
        if (!hub) return void get(text.trim())
        void search.run(async () => setFound(await api<Found[]>('GET', `/api/library?${new URLSearchParams({ q: text, author: place === 'unsloth' ? 'unsloth' : '', engine: source.engine })}`)))
      }}>
        <Field label={hub ? 'Nome del modello' : 'Nome nella libreria'} hint={hub ? undefined : out('https://ollama.com/search?c=tools', 'Sfoglia i modelli che usano gli strumenti')}>
          {(p) => (
            <span className="flex gap-2">
              <input {...p} type="search" required={!hub} autoCapitalize="none" autoComplete="off" spellCheck={false} placeholder={hub ? 'qwen, gemma, deepseek…' : 'qwen3.5:9b'} className={input} value={text} onChange={(e) => setText(e.target.value)} />
              <Button type="submit" className="shrink-0" busy={hub ? search.busy : busy}>{hub ? <><Search className="size-4" aria-hidden />Cerca</> : 'Scarica'}</Button>
            </span>
          )}
        </Field>
      </form>
      <Problem>{search.error}</Problem>
      <div aria-live="polite">
        {found?.length === 0 && <p>Nessun modello con questo nome. Prova una parola sola, o cerca in tutto Hugging Face.</p>}
        {found?.map((m) => <Versions key={m.id} model={m} source={source} hardware={hardware} context={context} get={get} busy={busy} />)}
      </div>
    </section>
  )
}
