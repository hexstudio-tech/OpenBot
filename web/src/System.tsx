import { useState } from 'react'
import { api, useAction, useData } from './lib'
import { usePrefs } from './prefs'
import { Button, Field, input, More, Panel, Problem, Toggle } from './ui'

type Data = { version: string; autostart: boolean; awake: boolean; data: string }

export function AutostartPanel() {
  const { data, error, reload } = useData<Data>('/api/system', () => false)
  const { busy, error: problem, run } = useAction()
  return (
    <Panel title="Avvio">
      {data && (
        <Toggle
          label="Avvia con il computer"
          hint="Così automazioni, notifiche e accesso da fuori funzionano senza pensarci."
          checked={data.autostart}
          disabled={busy}
          onChange={(autostart) => run(async () => { await api('PUT', '/api/system', { autostart }).finally(reload) })}
        />
      )}
      <Problem>{error || problem}</Problem>
    </Panel>
  )
}

export function AwakePanel() {
  const { data, error, reload } = useData<Data>('/api/system', () => false)
  const { busy, error: problem, run } = useAction()
  return (
    <Panel title="Sospensione">
      {data && (
        <Toggle
          label="Non far dormire il computer"
          hint="Finché RustDot è acceso il computer non va in sospensione, così risponde sempre. Lo schermo si spegne come prima. Su un portatile lascia aperto il coperchio."
          checked={data.awake}
          disabled={busy}
          onChange={(awake) => run(async () => { await api('PUT', '/api/system', { awake }).finally(reload) })}
        />
      )}
      <Problem>{error || problem}</Problem>
      <More title="Preferisci che dorma e si svegli da solo?">
        <div className="space-y-2">
          <p>Un computer che dorme non riceve niente da internet: a svegliarlo deve essere un altro dispositivo acceso, nella stessa rete.</p>
          <ol className="list-decimal space-y-1 pl-5">
            <li>Installa RustDot su un dispositivo piccolo sempre acceso, per esempio un Raspberry Pi, e usa quello come assistente.</li>
            <li>Nel suo passo Modello scegli «Chiave API o altro server» e scrivi l’indirizzo di questo computer.</li>
            <li>Attiva «Sveglialo quando serve».</li>
          </ol>
          <p>Quando arriva una richiesta dal telefono, il dispositivo piccolo la riceve, sveglia questo computer e aspetta il modello. Posta, agenda e automazioni senza modello funzionano anche mentre dorme.</p>
        </div>
      </More>
    </Panel>
  )
}

export function ProgramPanel() {
  const { data } = useData<Data>('/api/system', () => false)
  const [found, setFound] = useState<string | null>()
  const [ended, setEnded] = useState('')
  const { busy, error, run } = useAction()
  const restarted = async (old: string) => {
    for (let i = 0; i < 60; i++) {
      await new Promise((done) => setTimeout(done, 1000))
      const now = await api<Data>('GET', '/api/system').catch(() => null)
      if (now && now.version !== old) return location.reload()
    }
    throw new Error('RustDot non è ripartito da solo: aprilo di nuovo dal computer.')
  }
  if (ended) return <Panel title="Programma"><p role="status">{ended}</p></Panel>
  return (
    <Panel title="Programma">
      {data && <p>Versione {data.version}. <span className="text-muted wrap-anywhere">I dati sono in <code>{data.data}</code>: per un backup copia tutta la cartella.</span></p>}
      <p role="status" className={found === undefined ? 'sr-only' : ''}>{found === undefined ? '' : found ? `È disponibile la versione ${found}.` : 'Hai già l’ultima versione.'}</p>
      <div className="flex flex-wrap gap-2">
        {found ? (
          <Button look="primary" busy={busy} onClick={() => run(async () => { await api('POST', '/api/system/update'); await restarted(data!.version) })}>{busy ? 'Aggiorno e riavvio…' : 'Aggiorna e riavvia'}</Button>
        ) : (
          <Button busy={busy} onClick={() => run(async () => setFound((await api<{ available: string | null }>('GET', '/api/system/update')).available))}>Cerca aggiornamenti</Button>
        )}
        <Button look="danger" disabled={busy} onClick={() => {
          if (confirm('Spegnere RustDot? Incarichi, automazioni e accesso da fuori si fermano finché non lo riapri dal computer.')) {
            void run(async () => { await api('POST', '/api/system/quit'); setEnded('RustDot è spento. Per riaccenderlo aprilo dal computer.') })
          }
        }}>Spegni RustDot</Button>
      </div>
      <Problem>{error}</Problem>
    </Panel>
  )
}

export function PasswordPanel() {
  const { name } = usePrefs()
  const [form, setForm] = useState({ current: '', password: '' })
  const [done, setDone] = useState(false)
  const { busy, error, run } = useAction()
  const set = (key: keyof typeof form) => (e: { target: { value: string } }) => { setDone(false); setForm({ ...form, [key]: e.target.value }) }
  return (
    <Panel title="Password e dispositivi">
      <p className="text-muted">Con la stessa password entri da ogni dispositivo. Cambiandola, tutti gli altri vengono scollegati: è il modo per escludere un telefono perso.</p>
      <form className="space-y-4" onSubmit={(e) => {
        e.preventDefault()
        void run(async () => { await api('PUT', '/api/password', form); setForm({ current: '', password: '' }); setDone(true) })
      }}>
        <input type="text" name="username" autoComplete="username" value="rustdot" readOnly hidden />
        <Field label="Password attuale">{(p) => <input {...p} required type="password" autoComplete="current-password" className={input} value={form.current} onChange={set('current')} />}</Field>
        <Field label="Nuova password" hint="Almeno 10 caratteri">{(p) => <input {...p} required type="password" minLength={10} autoComplete="new-password" className={input} value={form.password} onChange={set('password')} />}</Field>
        <Problem>{error}</Problem>
        <div className="flex flex-wrap items-center gap-3">
          <Button type="submit" busy={busy}>Cambia la password</Button>
          <span role="status" className="text-done">{done && 'Password cambiata'}</span>
        </div>
      </form>
      <Button className="self-start" disabled={busy} onClick={() => run(async () => { await api('POST', '/api/logout'); location.reload() })}>Esci da {name} su questo dispositivo</Button>
    </Panel>
  )
}
