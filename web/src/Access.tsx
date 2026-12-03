import { useState } from 'react'
import { api, useAction } from './lib'
import { usePrefs } from './prefs'
import { Button, Field, input, Problem } from './ui'

/** First configuration, or login. */
export function Access({ setup, code: initial }: { setup: boolean; code: string }) {
  const [code, setCode] = useState(initial)
  const [password, setPassword] = useState('')
  const { name } = usePrefs()
  const { busy, error, run } = useAction()
  const submit = () => run(async () => {
    if (setup) await api('POST', '/api/setup', { code, password, public_url: location.origin })
    else await api('POST', '/api/login', { password })
    if (setup) location.hash = '/configura'
    location.reload()
  })
  return (
    <main className="mx-auto flex min-h-dvh max-w-sm flex-col justify-center px-4 py-10">
      <img src="/icon.svg" alt="" width={56} height={56} className="mb-6 size-14 rounded-xl" />
      <h1 className="text-2xl font-bold">{setup ? 'Benvenuto in RustDot' : `Accedi a ${name}`}</h1>
      {setup && <p className="mt-2 text-muted">Per prima cosa scegli la password. La userai per entrare da tutti i tuoi dispositivi.</p>}
      <form className="mt-6 space-y-4" onSubmit={(e) => { e.preventDefault(); void submit() }}>
        {/* the page opened by RustDot itself already has the code */}
        {setup && !initial && (
          <Field label="Codice di configurazione" hint="Serve una volta sola e prova che sei davanti al computer di RustDot, così nessun altro può scegliere la password al posto tuo. Per non doverlo scrivere apri RustDot dal menù delle app di quel computer: la pagina lo ha già.">
            {(p) => <input {...p} required autoComplete="off" spellCheck={false} className={`${input} font-mono`} value={code} onChange={(e) => setCode(e.target.value.trim())} />}
          </Field>
        )}
        {/* lets password managers save the entry */}
        <input type="text" name="username" autoComplete="username" value="rustdot" readOnly hidden />
        <Field label="Password" hint={setup ? 'Almeno 10 caratteri' : undefined}>
          {(p) => (
            <input {...p} required type="password" name="password" minLength={setup ? 10 : undefined} autoComplete={setup ? 'new-password' : 'current-password'} autoFocus className={input} value={password} onChange={(e) => setPassword(e.target.value)} />
          )}
        </Field>
        <Problem>{error}</Problem>
        <Button type="submit" look="primary" className="w-full" busy={busy}>{setup ? 'Imposta la password' : 'Accedi'}</Button>
      </form>
    </main>
  )
}
