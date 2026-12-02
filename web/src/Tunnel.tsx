import { useState } from 'react'
import { api, useAction, useData } from './lib'
import { Button, buttonLink, Copy, Field, input, Panel, Problem, Spinner } from './ui'

type State = { mode: 'off' | 'quick' | 'fixed'; logged_in: boolean; online: boolean; url: string; error: string; login_url: string }

/** `next`: where to go on from the new address, during the first configuration. */
export function TunnelPanel({ next }: { next?: string }) {
  const { data, error, reload } = useData<State>('/api/tunnel')
  const [name, setName] = useState('openbot')
  const { busy, error: problem, run } = useAction()
  const choose = (mode: State['mode']) => run(async () => { await api('PUT', '/api/tunnel', { mode, name }); await reload() })
  const login = () => {
    // opened during the click, or the browser blocks it
    const page = window.open('', '_blank')
    void run(async () => {
      try {
        const { url } = await api<{ url: string }>('POST', '/api/tunnel/login')
        if (page) page.location.href = url
      } catch (e) {
        page?.close()
        throw e
      }
    })
  }
  const here = data?.url === location.origin
  const off = () => {
    if (!here || confirm('Stai usando OpenBot da questo indirizzo: dopo potrai aprirlo solo dal computer su cui gira. Spegnerlo?')) void choose('off')
  }
  const forget = () => {
    if (confirm(`Scollegare Cloudflare? ${data?.mode === 'fixed' ? `${data.url} smetterà di funzionare. ` : ''}Il nome resta nel DNS del tuo dominio, da dove puoi eliminarlo.`)) {
      void run(async () => { await api('DELETE', '/api/tunnel/login'); await reload() })
    }
  }

  const address = data && data.mode !== 'off' && (
    <>
      <div className="flex items-center gap-2">
        <a href={data.url} target="_blank" rel="noreferrer" translate="no" className="min-w-0 grow text-lg font-semibold wrap-anywhere text-carbon underline underline-offset-2">{data.url.replace('https://', '')}</a>
        <Copy text={data.url} />
      </div>
      <p role="status" className={data.online ? 'text-done' : 'flex items-center gap-2 text-muted'}>
        {data.online ? (data.mode === 'fixed' ? 'Raggiungibile. Riparte da solo con OpenBot.' : 'Raggiungibile, finché OpenBot resta acceso. Poi l’indirizzo cambia.') : <><Spinner /> Mi collego a Cloudflare…</>}
      </p>
      {data.online && next && !here && (
        <div className="space-y-2">
          <a href={`${data.url}/#${next}`} className={buttonLink('primary')}>Continua dal nuovo indirizzo</a>
          <p className="text-sm text-muted">Ti chiederà la password appena scelta. Un indirizzo nuovo può impiegare un minuto prima di aprirsi.</p>
        </div>
      )}
    </>
  )
  return (
    <Panel title="Accesso da fuori casa">
      {!data && <p className="text-muted">{error ? '' : 'Controllo l’indirizzo…'}</p>}
      {address}
      {data && data.mode !== 'fixed' && (data.logged_in ? (
        <form className="space-y-3" onSubmit={(e) => { e.preventDefault(); void choose('fixed') }}>
          <p className="text-done">Cloudflare è collegato.</p>
          <Field label="Nome del tuo indirizzo" hint={`Diventa ${name || 'nome'}.iltuodominio, sul dominio scelto durante l’accesso.`}>
            {(p) => <input {...p} required pattern="[A-Za-z0-9](?:[A-Za-z0-9\-]*[A-Za-z0-9])?" title="Lettere, numeri e trattini" maxLength={63} autoCapitalize="none" spellCheck={false} className={input} value={name} onChange={(e) => setName(e.target.value)} />}
          </Field>
          <Button type="submit" look="primary" busy={busy}>Crea l’indirizzo fisso</Button>
        </form>
      ) : data.login_url ? (
        <div className="space-y-3">
          <p role="status" className="flex items-center gap-2"><Spinner /> Aspetto che tu scelga il dominio nella pagina di Cloudflare…</p>
          <a href={data.login_url} target="_blank" rel="noreferrer" className={buttonLink()}>Apri la pagina di Cloudflare</a>
        </div>
      ) : (
        <div className="space-y-3">
          <p>Con un account Cloudflare OpenBot ha un indirizzo fisso e gratuito. Accedi una volta sola, scegli il dominio e al resto pensa lui.</p>
          <p className="text-sm text-muted">Serve un dominio gestito da Cloudflare: senza, Cloudflare dà soltanto indirizzi temporanei.</p>
          <Button look={data.mode === 'off' ? 'primary' : 'plain'} busy={busy} onClick={login}>Accedi a Cloudflare</Button>
        </div>
      ))}
      {data?.mode === 'off' && (
        <div className="space-y-2 border-t border-line pt-4">
          <p className="text-muted">Vuoi solo provare? Un indirizzo temporaneo non richiede account, ma cambia a ogni avvio.</p>
          <Button disabled={busy} onClick={() => choose('quick')}>Usa un indirizzo temporaneo</Button>
        </div>
      )}
      <Problem>{problem || error || (data?.error && `Il collegamento è caduto e riprovo da solo: ${data.error}`)}</Problem>
      {data && (data.mode !== 'off' || data.logged_in) && (
        <div className="-mx-2 flex flex-wrap gap-2 border-t border-line pt-3">
          {data.mode !== 'off' && <Button look="danger" disabled={busy} onClick={off}>Spegni l’accesso da fuori</Button>}
          {data.logged_in && <Button look="danger" disabled={busy} onClick={forget}>Scollega Cloudflare</Button>}
        </div>
      )}
    </Panel>
  )
}
