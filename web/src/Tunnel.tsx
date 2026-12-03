import { useState } from 'react'
import { api, useAction, useData } from './lib'
import { Button, buttonLink, Choice, Copy, Field, input, Panel, Problem, Spinner } from './ui'

type State = { mode: 'off' | 'quick' | 'fixed' | 'tailscale'; logged_in: boolean; online: boolean; url: string; error: string; login_url: string; tailscale: { available: boolean; known: boolean } }

/** `next`: where to go on from the new address, during the first configuration. */
export function TunnelPanel({ next }: { next?: string }) {
  const { data, error, reload } = useData<State>('/api/tunnel')
  const [name, setName] = useState('openbot')
  const [way, setWay] = useState<'none' | 'domain'>()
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

  const leave = () => {
    if (confirm(`Scollegare Tailscale? ${data?.mode === 'tailscale' ? `${data.url} smetterà di funzionare.` : ''}`)) {
      void run(async () => { await api('DELETE', '/api/tunnel/tailscale'); await reload() })
    }
  }
  const tailscale = data?.mode === 'tailscale'
  const domain = (way ?? (data && (data.mode === 'fixed' || data.logged_in || (data.login_url && !tailscale)) ? 'domain' : 'none')) === 'domain'

  // Tailscale's address is known only at the end
  const address = data && data.mode !== 'off' && (!tailscale || data.online || (!data.login_url && data.url.includes('.ts.net'))) && (
    <>
      <div className="flex items-center gap-2">
        <a href={data.url} target="_blank" rel="noreferrer" translate="no" className="min-w-0 grow text-lg font-semibold wrap-anywhere text-carbon underline underline-offset-2">{data.url.replace('https://', '')}</a>
        <Copy text={data.url} />
      </div>
      <p role="status" className={data.online ? 'text-done' : 'flex items-center gap-2 text-muted'}>
        {data.online ? (data.mode !== 'quick' ? 'Raggiungibile. Riparte da solo con OpenBot.' : 'Raggiungibile, finché OpenBot resta acceso. Poi l’indirizzo cambia.') : <><Spinner /> Mi collego a {tailscale ? 'Tailscale' : 'Cloudflare'}…</>}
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
      {data && (data.mode === 'off' || data.mode === 'quick') && (
        <Choice label="Hai un dominio?" value={domain ? 'domain' : 'none'} options={[['none', 'Non ho un dominio'], ['domain', 'Ho un dominio']]} onChange={setWay} />
      )}
      {data && !domain && !tailscale && data.mode !== 'fixed' && (
        <div className="space-y-3">
          <p>Con un account Tailscale gratuito OpenBot ha un indirizzo fisso che finisce per ts.net. Sul telefono non devi installare niente: si apre nel browser.</p>
          {data.tailscale.available ? (
            <>
              <ol className="list-decimal space-y-1 pl-5">
                <li>Premi il pulsante e aspetta la pagina di Tailscale.</li>
                <li>Entra o crea l’account, e conferma il collegamento.</li>
                <li>Se si apre una seconda pagina, accetta di attivare Funnel.</li>
              </ol>
              <p className="text-sm text-muted">Gli altri dispositivi dello stesso account Tailscale possono raggiungere anche i programmi attivi su questo computer, per esempio Ollama: usa un account solo tuo.</p>
              <Button look="primary" busy={busy} onClick={() => choose('tailscale')}>Crea l’indirizzo fisso</Button>
            </>
          ) : (
            <>
              <p>Prima installa Tailscale su questo computer e aprilo, poi torna qui.</p>
              <div className="flex flex-wrap gap-2">
                <a href="https://tailscale.com/download" target="_blank" rel="noreferrer" className={buttonLink('primary')}>Scarica Tailscale</a>
                <Button onClick={() => void reload()}>Controlla di nuovo</Button>
              </div>
            </>
          )}
        </div>
      )}
      {tailscale && data.login_url && (
        <div className="space-y-3">
          <p role="status" className="flex items-center gap-2"><Spinner /> {data.login_url.includes('/f/') ? 'Manca l’ultimo permesso: attiva Funnel, che apre l’indirizzo a internet.' : 'Aspetto che tu entri nella pagina di Tailscale…'}</p>
          <a href={data.login_url} target="_blank" rel="noreferrer" className={buttonLink('primary')}>{data.login_url.includes('/f/') ? 'Attiva Funnel' : 'Apri la pagina di Tailscale'}</a>
        </div>
      )}
      {tailscale && !data.login_url && !address && <p role="status" className="flex items-center gap-2 text-muted"><Spinner /> Preparo Tailscale. La prima volta può volerci qualche minuto…</p>}
      {data && domain && !tailscale && data.mode !== 'fixed' && (data.logged_in ? (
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
          <p>Con un dominio gestito da Cloudflare OpenBot ha un indirizzo fisso tutto tuo. Accedi una volta sola, scegli il dominio e al resto pensa lui.</p>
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
      {data && (data.mode !== 'off' || data.logged_in || data.tailscale.known) && (
        <div className="-mx-2 flex flex-wrap gap-2 border-t border-line pt-3">
          {data.mode !== 'off' && <Button look="danger" disabled={busy} onClick={off}>Spegni l’accesso da fuori</Button>}
          {data.logged_in && <Button look="danger" disabled={busy} onClick={forget}>Scollega Cloudflare</Button>}
          {(data.tailscale.known || tailscale) && <Button look="danger" disabled={busy} onClick={leave}>Scollega Tailscale</Button>}
        </div>
      )}
    </Panel>
  )
}
