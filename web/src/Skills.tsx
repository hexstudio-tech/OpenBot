import { BookOpenCheck } from 'lucide-react'
import { useRef, useState } from 'react'
import { api, useAction, useData } from './lib'
import { Button, Field, input, Problem, Toggle } from './ui'

export type Skill = { name: string; words: string; groups: string; text: string; enabled: boolean; built_in: boolean; changed: boolean }
export const useSkills = () => useData<Skill[]>('/api/skills')

const blank: Skill = { name: '', words: '', groups: '', text: '', enabled: true, built_in: false, changed: false }

/** Files in the common SKILL.md format: a heading between lines of dashes, then the text. */
function fromFile(text: string): Partial<Skill> {
  const match = /^---\s*\n([\s\S]*?)\n---\s*\n([\s\S]*)$/.exec(text.replace(/\r/g, ''))
  const field = (name: string) => new RegExp(`^${name}:\\s*["']?(.*?)["']?\\s*$`, 'm').exec(match?.[1] ?? '')?.[1] ?? ''
  return { name: field('name').slice(0, 80), text: (match?.[2] ?? text).trim() }
}

/** Methods for kinds of jobs: the built-in ones can be changed, and new ones added. */
export function Skills({ groups }: { groups: string[] }) {
  const { data, error, reload } = useSkills()
  const [draft, setDraft] = useState<Skill>(blank)
  const [known, setKnown] = useState(false)
  const dialog = useRef<HTMLDialogElement>(null)
  const file = useRef<HTMLInputElement>(null)
  const action = useAction()
  const open = (s: Skill) => { setDraft(s); setKnown(!!s.name); dialog.current?.showModal() }
  const save = (s: Skill) => action.run(async () => { await api('PUT', '/api/skills', s); await reload() })
  const back = (s: Skill) => {
    if (confirm(s.built_in ? `Riportare «${s.name}» a com’era all’inizio?` : `Eliminare l’abilità «${s.name}»?`)) {
      void action.run(async () => { await api('DELETE', `/api/skills/${encodeURIComponent(s.name)}`); dialog.current?.close(); await reload() })
    }
  }
  const chosen = draft.groups.split(',').map((g) => g.trim()).filter(Boolean)
  return (
    <>
      <p className="max-w-prose text-muted">Un’abilità spiega al modello come si fa bene un lavoro. Entra da sola quando la tua richiesta contiene le sue parole, oppure la scegli tu quando scrivi. Così anche un modello piccolo segue un metodo già pronto. Puoi crearne una anche in un incarico: «salva questo metodo come abilità».</p>
      <Problem>{error || (!dialog.current?.open && action.error)}</Problem>
      <ul className="grid gap-3 sm:grid-cols-2">
        {data?.map((s) => (
          <li key={s.name} className="tile rise flex flex-col rounded-lg border border-line bg-paper p-4">
            <h3 className="flex items-start gap-2 font-bold"><BookOpenCheck className="mt-0.5 size-5 shrink-0 text-carbon" aria-hidden /><span className="min-w-0 wrap-anywhere">{s.name}</span></h3>
            <p className="mt-1 text-sm text-muted">{[s.built_in ? (s.changed ? 'Modificata da te' : 'Di RustDot') : 'Tua', s.groups && `usa ${s.groups}`, !s.enabled && 'spenta'].filter(Boolean).join(', ')}</p>
            <p className="mt-2 line-clamp-2 grow text-sm wrap-anywhere text-muted">{s.text.replace(/^\d+\.\s*/gm, '')}</p>
            <div className="mt-2 -mb-2 -ml-4 flex flex-wrap">
              <Button look="quiet" onClick={() => open(s)}>Apri<span className="sr-only"> {s.name}</span></Button>
              <Button look="quiet" disabled={action.busy} onClick={() => save({ ...s, enabled: !s.enabled })}>{s.enabled ? 'Spegni' : 'Accendi'}<span className="sr-only"> {s.name}</span></Button>
            </div>
          </li>
        ))}
      </ul>
      <div className="flex flex-wrap gap-2">
        <Button look="primary" onClick={() => open(blank)}>Crea un’abilità</Button>
        <Button onClick={() => file.current?.click()}>Importa un file SKILL.md</Button>
        <input ref={file} type="file" accept=".md,.txt,text/markdown" hidden onChange={async (e) => {
          const f = e.target.files?.[0]
          e.target.value = ''
          if (!f) return
          open({ ...blank, ...fromFile(await f.text()) })
          setKnown(false)
        }} />
      </div>
      <dialog ref={dialog} aria-label="Abilità" className="sheet sm:max-w-xl">
        <form className="space-y-4" onSubmit={(e) => { e.preventDefault(); void save(draft).then((ok) => ok && dialog.current?.close()) }}>
          <h2 className="text-xl font-bold">{known ? draft.name : 'Nuova abilità'}</h2>
          {!known && <Field label="Nome">{(p) => <input {...p} required maxLength={80} className={input} value={draft.name} onChange={(e) => setDraft({ ...draft, name: e.target.value })} />}</Field>}
          <Field label="Parole che la richiamano" hint="Separale con una virgola. «riassum mail» vale quando ci sono tutte e due; basta l’inizio della parola.">
            {(p) => <textarea {...p} rows={2} className={input} value={draft.words} onChange={(e) => setDraft({ ...draft, words: e.target.value })} />}
          </Field>
          <Field label="Come si fa" hint="Passi numerati, concreti. Più è breve, meno contesto occupa. Se lo hai importato, leggilo prima di salvare: il modello lo seguirà.">
            {(p) => <textarea {...p} required rows={12} maxLength={6000} className={input} value={draft.text} onChange={(e) => setDraft({ ...draft, text: e.target.value })} />}
          </Field>
          {groups.length > 0 && (
            <fieldset>
              <legend className="font-semibold">Strumenti che le servono</legend>
              <div className="mt-1 flex flex-wrap gap-x-5">
                {[...new Set([...groups, ...chosen])].map((g) => (
                  <label key={g} className="flex min-h-11 items-center gap-2">
                    <input type="checkbox" className="size-5 accent-carbon" checked={chosen.includes(g)} onChange={(e) => setDraft({ ...draft, groups: (e.target.checked ? [...chosen, g] : chosen.filter((x) => x !== g)).join(', ') })} />
                    {g}
                  </label>
                ))}
              </div>
            </fieldset>
          )}
          <Toggle label="Accesa" checked={draft.enabled} onChange={(enabled) => setDraft({ ...draft, enabled })} />
          <Problem>{action.error}</Problem>
          <div className="flex flex-wrap gap-2">
            <Button type="submit" look="primary" busy={action.busy}>Salva l’abilità</Button>
            <Button look="quiet" onClick={() => dialog.current?.close()}>Annulla</Button>
            {known && (draft.changed || !draft.built_in) && <Button look="danger" disabled={action.busy} onClick={() => back(draft)}>{draft.built_in ? 'Riporta all’originale' : 'Elimina'}</Button>}
          </div>
        </form>
      </dialog>
    </>
  )
}
